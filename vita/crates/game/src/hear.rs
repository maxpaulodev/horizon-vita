//! From what is to be heard to the mixer. A thread of its own reads recordings when they are first wanted and keeps
//! the latest, reads music as it plays, or makes the sounds itself where the player has no copy of the game's.
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::random::Random;
use horizon_vita_core::recordings::{Book, unfold};
use horizon_vita_core::sound::{Heard, Hum, Made, Mixer, RATE, Sound, synthesize};
use horizon_vita_ogg::Ogg;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Bytes of recordings that stay in memory, two to a sample.
const KEPT: usize = 6 << 20;
/// Seconds of music read ahead, and between two pieces: `Musics.GAME`.
const READ_AHEAD: f32 = 1.5;
const SILENCE: (f32, f32) = (600.0, 1200.0);

/// How loud on the left and right, and how high.
#[derive(Clone, Copy)]
struct Way {
    volume: f32,
    pan: f32,
    pitch: f32,
}
enum Order {
    Take(u16, Way),
    Made(Made, Way),
    /// A recording that goes on, by the number of its hum.
    Hum(u32, u16),
    Music(PathBuf),
    /// No more of it.
    Hush,
}
/// A record on a jukebox: where that stands, and how long it plays already.
struct Record {
    at: [f64; 3],
    time: f32,
}

pub struct Speaker {
    mixer: Arc<Mutex<Mixer>>,
    orders: Sender<Order>,
    book: Option<Arc<Book>>,
    random: Random,
    music: Vec<PathBuf>,
    /// Seconds until the next piece, and which was last.
    until: f32,
    last: usize,
    folder: String,
    record: Option<Record>,
    /// The hums there are: their numbers, what they are and how loud their recording is to be.
    hums: Vec<(u32, &'static str, f32, f32)>,
}

impl Speaker {
    pub fn new(mixer: Arc<Mutex<Mixer>>, folder: &str, seed: u64) -> Self {
        let path = format!("{folder}/sounds.hvs");
        let opened = File::open(&path).ok().and_then(|f| {
            let mut f = BufReader::new(f);
            match Book::read(&mut f) {
                Ok((book, start)) => {
                    crate::platform::log(&format!("sounds {path}: {} events, {} takes", book.events.len(), book.clips.len()));
                    Some((Arc::new(book), f.into_inner(), start))
                }
                Err(e) => {
                    crate::platform::log(&format!("sounds {path} not used: {e}"));
                    None
                }
            }
        });
        let mut music: Vec<PathBuf> = std::fs::read_dir(format!("{folder}/music")).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "ogg")).collect();
        music.sort();
        let book = opened.as_ref().map(|o| o.0.clone());
        let (orders, wanted) = channel();
        let to = mixer.clone();
        let spawned = std::thread::Builder::new().name("hear".into()).stack_size(256 << 10).spawn(move || {
            crate::platform::pin_reader();
            Reader { takes: opened, made: HashMap::new(), kept: HashMap::new(), size: 0, turn: 0, mixer: to }.run(&wanted);
        });
        if let Err(e) = spawned {
            crate::platform::log(&format!("no sounds: {e}"));
        }
        Self { mixer, orders, book, random: Random::new(seed), music, until: 40.0, last: usize::MAX, folder: folder.into(), record: None, hums: Vec::new() }
    }

    /// Plays something `off` from the ear, for one who looks toward `yaw`.
    pub fn play(&mut self, h: &Heard, blocks: &Blocks, off: [f32; 3], yaw: f32, master: f32) {
        let (mut volume, mut pitch) = (h.volume, h.pitch);
        let mut take = None;
        let near = |r: &Record| (0..3).all(|i| (r.at[i] - h.at[i]).abs() < 0.1);
        if h.sound == Sound::Hush {
            if self.record.as_ref().is_some_and(near) {
                self.record = None;
                self.silence();
            }
            return;
        }
        if let Some(disc) = h.sound.event().and_then(|e| e.strip_prefix("music_disc.")) {
            let path = PathBuf::from(format!("{}/music/records/{disc}.ogg", self.folder));
            if path.exists() {
                self.silence();
                self.record = Some(Record { at: h.at, time: 0.0 });
                let _ = self.orders.send(Order::Music(path));
            }
            return;
        }
        if let Some(book) = &self.book {
            let event = match h.sound {
                Sound::Block(deed, id) => {
                    let Some(tone) = book.blocks.get(blocks.get(id).block).map(|&t| &book.tones[t as usize]) else { return };
                    (volume, pitch) = deed.play(tone.volume, tone.pitch);
                    &tone.events[deed as usize]
                }
                other => other.event().unwrap_or(""),
            };
            let Some(t) = book.choose(event, &mut self.random) else { return };
            (volume, pitch) = (volume * t.volume, pitch * t.pitch);
            take = Some(t.clip);
        } else if let Sound::Block(deed, _) = h.sound {
            // What is made here is as loud as it should be already.
            volume = if deed == horizon_vita_core::recordings::Deed::Fall { 1.5 } else { 1.0 };
        } else if volume < 0.5 {
            volume = 1.0;
        }
        let far = off.iter().map(|v| v * v).sum::<f32>().sqrt();
        let loud = volume.min(1.0) * (1.0 - far / (16.0 * volume.max(1.0))).max(0.0) * master;
        if loud < 0.005 {
            return;
        }
        let (sin, cos) = yaw.sin_cos();
        let way = Way { volume: loud, pan: (-off[0] * cos - off[2] * sin) / far.max(2.0), pitch: pitch.clamp(0.5, 2.0) };
        let order = match take {
            Some(clip) => Order::Take(clip, way),
            None => match h.sound.made(|id| blocks.get(id).material) {
                Some(m) => Order::Made(m, way),
                None => return,
            },
        };
        let _ = self.orders.send(order);
    }

    /// What goes on sounding now.
    pub fn hum(&mut self, all: &[Hum], ear: [f64; 3], yaw: f32, master: f32) {
        let Some(book) = &self.book else { return };
        if all.is_empty() && self.hums.is_empty() {
            return;
        }
        self.hums.retain(|h| all.iter().any(|a| (a.key, a.name) == (h.0, h.1)));
        for a in all {
            if self.hums.iter().all(|h| h.0 != a.key) && let Some(t) = book.choose(a.name, &mut self.random) {
                self.hums.push((a.key, a.name, t.volume, t.pitch));
                let _ = self.orders.send(Order::Hum(a.key, t.clip));
            }
        }
        let (sin, cos) = yaw.sin_cos();
        let now: Vec<_> = self
            .hums
            .iter()
            .filter_map(|h| {
                let a = all.iter().find(|a| a.key == h.0)?;
                let off: [f32; 3] = std::array::from_fn(|i| (a.at[i] - ear[i]) as f32);
                let far = off.iter().map(|v| v * v).sum::<f32>().sqrt();
                let loud = (a.volume * h.2).min(1.0) * (1.0 - far / 16.0).max(0.0) * master;
                Some((a.key, loud, (-off[0] * cos - off[2] * sin) / far.max(2.0), (a.pitch * h.3).clamp(0.5, 2.0)))
            })
            .collect();
        if let Ok(mut m) = self.mixer.lock() {
            m.hums(&now);
        }
    }
    fn silence(&mut self) {
        let _ = self.orders.send(Order::Hush);
    }
    /// Lets a piece begin now and then, and a record sound from where it is: `ear`, and how loud all that is no
    /// music is.
    pub fn tick(&mut self, dt: f32, volume: f32, ear: [f64; 3], master: f32) {
        let Ok(mut mixer) = self.mixer.lock() else { return };
        if let Some(r) = &mut self.record {
            r.time += dt;
            let far = (0..3).map(|i| (r.at[i] - ear[i]).powi(2)).sum::<f64>().sqrt() as f32;
            // It goes on where nobody hears it.
            mixer.music.volume = ((1.0 - far / 64.0) * master).max(1e-5);
            if r.time > 3.0 && mixer.music.samples.is_empty() {
                (self.record, self.until) = (None, SILENCE.0);
            }
            return;
        }
        mixer.music.volume = volume;
        if self.music.is_empty() || volume == 0.0 {
            mixer.music.samples.clear();
            return;
        }
        if !mixer.music.samples.is_empty() {
            return;
        }
        drop(mixer);
        self.until -= dt;
        if self.until <= 0.0 {
            let n = self.music.len();
            // Not the same twice.
            let mut i = self.random.int(n as i32) as usize;
            i = if i == self.last { (i + 1) % n } else { i };
            self.last = i;
            self.until = SILENCE.0 + self.random.float() * (SILENCE.1 - SILENCE.0);
            let _ = self.orders.send(Order::Music(self.music[i].clone()));
        }
    }
}

struct Reader {
    takes: Option<(Arc<Book>, File, u64)>,
    made: HashMap<Made, Arc<Vec<i16>>>,
    /// Recordings in memory and when each was last wanted.
    kept: HashMap<u16, (Arc<Vec<i16>>, u32)>,
    size: usize,
    turn: u32,
    mixer: Arc<Mutex<Mixer>>,
}
impl Reader {
    fn run(mut self, orders: &Receiver<Order>) {
        if self.takes.is_none() {
            for m in Made::all() {
                self.made.insert(m, Arc::new(synthesize(m)));
            }
        }
        let mut music: Option<Ogg> = None;
        let mut ahead: Vec<[i16; 2]> = Vec::new();
        loop {
            let order = if music.is_some() {
                orders.recv_timeout(Duration::from_millis(60))
            } else {
                orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match order {
                Ok(Order::Take(clip, way)) => {
                    if let Some((data, rate)) = self.take(clip) {
                        self.play(data, rate, way);
                    }
                }
                Ok(Order::Made(m, way)) => {
                    if let Some(data) = self.made.get(&m).cloned() {
                        self.play(data, RATE, way);
                    }
                }
                Ok(Order::Hum(key, clip)) => {
                    if let Some((data, rate)) = self.take(clip)
                        && let Ok(mut m) = self.mixer.lock()
                    {
                        m.hum(key, data, rate);
                    }
                }
                Ok(Order::Hush) => {
                    music = None;
                    if let Ok(mut m) = self.mixer.lock() {
                        m.music.samples.clear();
                    }
                }
                Ok(Order::Music(path)) => match Ogg::file(&path) {
                    Ok(o) => {
                        if let Ok(mut m) = self.mixer.lock() {
                            m.music.rate = o.rate;
                        }
                        music = Some(o);
                    }
                    Err(e) => crate::platform::log(&format!("music {}: {e}", path.display())),
                },
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let Some(ogg) = &mut music else { continue };
            let (left, volume) = self.mixer.lock().map_or((0, 0.0), |m| (m.music.samples.len(), m.music.volume));
            if volume == 0.0 {
                music = None;
                continue;
            }
            // A little at a time: a sound may be wanted meanwhile.
            let mut more = true;
            while more && ahead.len() < ogg.rate as usize / 5 && left + ahead.len() < (ogg.rate as f32 * READ_AHEAD) as usize {
                more = ogg.next(|s| ahead.push(s.map(|v| (v * 32767.0) as i16)));
            }
            if let Ok(mut m) = self.mixer.lock() {
                m.music.samples.extend(ahead.drain(..));
            }
            if !more {
                music = None;
            }
        }
    }
    fn play(&self, data: Arc<Vec<i16>>, rate: f32, way: Way) {
        if let Ok(mut m) = self.mixer.lock() {
            m.play(data, rate, way.volume, way.pan, way.pitch);
        }
    }
    fn take(&mut self, clip: u16) -> Option<(Arc<Vec<i16>>, f32)> {
        self.turn += 1;
        let (book, file, start) = self.takes.as_mut()?;
        let c = *book.clips.get(clip as usize)?;
        if let Some(k) = self.kept.get_mut(&clip) {
            k.1 = self.turn;
            return Some((k.0.clone(), c.rate as f32));
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(c.bytes()).ok()?;
        bytes.resize(c.bytes(), 0);
        if let Err(e) = file.seek(SeekFrom::Start(*start + c.at as u64)).and_then(|_| file.read_exact(&mut bytes)) {
            crate::platform::log(&format!("sound {clip}: {e}"));
            return None;
        }
        let Some(data) = unfold(&bytes, c.samples as usize).map(Arc::new) else {
            // What was heard before makes room for what comes.
            (self.size, self.kept) = (0, HashMap::new());
            return None;
        };
        self.size += data.len() * 2;
        self.kept.insert(clip, (data.clone(), self.turn));
        while self.size > KEPT
            && self.kept.len() > 1
            && let Some(&old) = self.kept.iter().min_by_key(|k| k.1.1).map(|k| k.0)
        {
            self.size -= self.kept.remove(&old).map_or(0, |k| k.0.len() * 2);
        }
        Some((data, c.rate as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_vita_core::format::State;
    use horizon_vita_core::recordings::{Clip, Take, squeeze};
    #[test]
    fn a_recording_reaches_the_mixer_louder_from_near() {
        let folder = std::env::temp_dir().join(format!("hear-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let wave: Vec<i16> = (0..24000).map(|i| if i / 30 % 2 == 0 { 12000 } else { -12000 }).collect();
        let mut book = Book { clips: vec![Clip { at: 0, samples: 24000, rate: 24000 }], ..Default::default() };
        book.events.insert("entity.item.pickup".into(), vec![Take { clip: 0, volume: 1.0, pitch: 1.0, weight: 1 }]);
        let mut file = book.encode();
        file.extend(squeeze(&wave));
        std::fs::write(folder.join("sounds.hvs"), file).unwrap();
        let loud = |far: f32| {
            let mixer = Arc::new(Mutex::new(Mixer::default()));
            let mut s = Speaker::new(mixer.clone(), folder.to_str().unwrap(), 1);
            let h = Heard { sound: Sound::Named("entity.item.pickup"), at: [0.0; 3], volume: 1.0, pitch: 1.0 };
            s.play(&h, &Blocks::new(&[State::default()]), [0.0, 0.0, far], 0.0, 1.0);
            let mut out = vec![0i16; 9600];
            for _ in 0..200 {
                std::thread::sleep(Duration::from_millis(5));
                mixer.lock().unwrap().mix(&mut out);
                if out.iter().any(|v| *v != 0) {
                    break;
                }
            }
            out.iter().map(|v| v.unsigned_abs()).max().unwrap()
        };
        let (near, far, out) = (loud(1.0), loud(12.0), loud(17.0));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(near > 10000 && (2000..5000).contains(&far) && out == 0, "{near} {far} {out}");
    }
}
