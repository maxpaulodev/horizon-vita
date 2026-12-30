//! The worlds there are. Each has a folder under `saves`; `worlds.txt` beside them tells their names, seeds and which one
//! is open. To go to another the game is started again, which gives back every byte of the one before.
use crate::store::{with_new, write};
use std::path::{Path, PathBuf};

const LIST: &str = "worlds.txt";
/// So many letters a name may have.
pub const NAME: usize = 24;

#[derive(Clone, Debug, PartialEq)]
pub struct World {
    /// Its folder's name.
    pub id: String,
    pub name: String,
    pub seed: i64,
    /// Whether it begins with the land the world file holds.
    pub given: bool,
    pub survival: bool,
    /// Where one starts, once that is known.
    pub start: Option<[f64; 3]>,
}
impl World {
    fn line(&self) -> String {
        let start = self.start.map_or("- - -".into(), |s| format!("{} {} {}", s[0], s[1], s[2]));
        format!("world {} {} {} {} {start} {}\n", self.id, self.seed, self.given as u8, self.survival as u8, self.name)
    }
    fn parse(line: &str) -> Option<Self> {
        let mut w = line.strip_prefix("world ")?.splitn(8, ' ');
        let mut next = || w.next();
        let id = next()?.to_string();
        // It names a folder, and nothing outside.
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let (seed, given, survival) = (next()?.parse().ok()?, next()? == "1", next()? == "1");
        let start: Vec<Option<f64>> = (0..3).map(|_| next().and_then(|v| v.parse().ok())).collect();
        let start = if let [Some(x), Some(y), Some(z)] = start[..] { Some([x, y, z]) } else { None };
        Some(Self { id, name: tidy(next()?), seed, given, survival, start })
    }
}
/// A name on one line, not too long.
fn tidy(name: &str) -> String {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(NAME).collect();
    if name.is_empty() { "New World".into() } else { name }
}

/// `WorldOptions.parseSeed`: a number is itself, other text its hash as Java has it, and nothing leaves it to chance.
pub fn seed_of(text: &str, chance: i64) -> i64 {
    let text = text.trim();
    if text.is_empty() {
        return chance;
    }
    text.parse().unwrap_or_else(|_| text.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32)) as i64)
}

/// A page about worlds, and the row the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    /// All of them, and a new one after the last.
    List(usize),
    /// One of them: play, rename, delete, back.
    One(usize, usize),
    /// Name, seed, mode, create, back.
    New(usize),
}
impl Page {
    pub fn rows(self, worlds: usize) -> usize {
        match self {
            Page::List(_) => worlds + 1,
            Page::One(..) => 4,
            Page::New(_) => 5,
        }
    }
    pub fn row(self) -> usize {
        match self {
            Page::List(r) | Page::One(_, r) | Page::New(r) => r,
        }
    }
    pub fn at(self, row: usize) -> Self {
        match self {
            Page::List(_) => Page::List(row),
            Page::One(i, _) => Page::One(i, row),
            Page::New(_) => Page::New(row),
        }
    }
}

pub struct Worlds {
    root: PathBuf,
    pub list: Vec<World>,
    open: String,
}
impl Worlds {
    /// What there is. `given`: the world that the file comes with, which was the only one before there was a list.
    pub fn new(root: &str, given: Option<World>) -> Self {
        let root = PathBuf::from(root);
        let text = text_of(&root);
        let mut list: Vec<World> = text.lines().filter_map(World::parse).collect();
        let gone = |id: &str| text.lines().any(|l| l.strip_prefix("gone ") == Some(id));
        if let Some(g) = given.filter(|g| !list.iter().any(|w| w.id == g.id) && !gone(&g.id)) {
            list.insert(0, g);
        }
        let open = text.lines().find_map(|l| l.strip_prefix("open ")).unwrap_or("").to_string();
        let open = if list.iter().any(|w| w.id == open) { open } else { list.first().map_or(String::new(), |w| w.id.clone()) };
        let new = Self { root, list, open };
        // What was still being deleted when the game was closed.
        for f in std::fs::read_dir(new.root.join("saves")).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().ends_with(GONE) {
                let _ = empty(&f.path());
            }
        }
        new
    }
    pub fn at(&self) -> usize {
        self.list.iter().position(|w| w.id == self.open).unwrap_or(0)
    }
    /// The one that is played.
    pub fn now(&self) -> Option<&World> {
        self.list.get(self.at())
    }
    pub fn save(&self) -> std::io::Result<()> {
        self.save_without(None)
    }
    /// `gone`: a world of the file's that is not to come back by itself.
    fn save_without(&self, gone: Option<&str>) -> std::io::Result<()> {
        let was = text_of(&self.root);
        let mut text = format!("open {}\n", self.open);
        self.list.iter().for_each(|w| text += &w.line());
        was.lines().filter_map(|l| l.strip_prefix("gone ")).chain(gone).for_each(|id| text += &format!("gone {id}\n"));
        text += END;
        write(&self.root.join(LIST), text.as_bytes())
    }
    pub fn begin_at(&mut self, start: [f64; 3]) {
        let at = self.at();
        if let Some(w) = self.list.get_mut(at) {
            w.start = Some(start);
        }
    }
    /// Has another one open from the next start on.
    pub fn go(&mut self, at: usize) {
        if let Some(w) = self.list.get(at) {
            self.open = w.id.clone();
        }
    }
    pub fn add(&mut self, name: &str, seed: i64, survival: bool, chance: u64) -> usize {
        let mut id = chance;
        while self.list.iter().any(|w| w.id == format!("{id:016x}")) || self.folder(&format!("{id:016x}")).exists() {
            id = id.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(1);
        }
        self.list.push(World { id: format!("{id:016x}"), name: tidy(name), seed, given: false, survival, start: None });
        self.list.len() - 1
    }
    pub fn rename(&mut self, at: usize, name: &str) {
        if let Some(w) = self.list.get_mut(at) {
            w.name = tidy(name);
        }
    }
    fn folder(&self, id: &str) -> PathBuf {
        self.root.join("saves").join(id)
    }
    /// Deletes a world that is not the open one, with all that was built there.
    pub fn delete(&mut self, at: usize) -> std::io::Result<()> {
        if at == self.at() || at >= self.list.len() {
            return Ok(());
        }
        let w = self.list.remove(at);
        self.save_without(Some(&*w.id).filter(|_| w.given))?;
        // Thousands of files take a memory card a while: nobody waits for that.
        let (from, to) = (self.folder(&w.id), self.folder(&format!("{}{GONE}", w.id)));
        if from.exists() {
            std::fs::rename(from, &to)?;
            std::thread::Builder::new().name("delete".into()).stack_size(256 << 10).spawn(move || empty(&to))?;
        }
        Ok(())
    }
}
/// The last line of a list that was written to its end.
const END: &str = "end\n";
/// The list as it was written last: of two there is one whole, whenever the power went.
fn text_of(root: &Path) -> String {
    let path = root.join(LIST);
    [with_new(&path), path].iter().filter_map(|p| std::fs::read_to_string(p).ok()).find(|t| t.ends_with(END)).unwrap_or_default()
}
/// What a folder's name ends with that is being deleted.
const GONE: &str = ".gone";
/// Takes away a folder of saves: there are only files in it.
fn empty(folder: &Path) -> std::io::Result<()> {
    for f in std::fs::read_dir(folder)?.flatten() {
        std::fs::remove_file(f.path())?;
    }
    std::fs::remove_dir(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_is_read_as_the_game_reads_it() {
        assert_eq!([seed_of(" -42 ", 7), seed_of("", 7), seed_of("9223372036854775807", 7)], [-42, 7, i64::MAX]);
        // The well-known one of the game's early days.
        assert_eq!(seed_of("Glacier", 7), 1_772_835_215);
    }
    #[test]
    fn worlds_come_and_go_and_the_first_one_stays() {
        let root = std::env::temp_dir().join(format!("horizon-vita-worlds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("saves")).unwrap();
        let given = World { id: "56f4".into(), name: "First world".into(), seed: 960, given: true, survival: true, start: Some([1.5, 70.0, -3.5]) };
        let open = || Worlds::new(root.to_str().unwrap(), Some(given.clone()));
        let mut w = open();
        assert_eq!(w.now(), Some(&given));
        let at = w.add("  My   second\nworld ", -5, false, 77);
        w.go(at);
        w.begin_at([8.5, 90.0, 8.5]);
        w.save().unwrap();
        let mut w = open();
        assert_eq!((w.list.len(), &w.list[0]), (2, &given));
        let now = w.now().unwrap().clone();
        assert_eq!((&*now.name, now.seed, now.start, now.survival), ("My second world", -5, Some([8.5, 90.0, 8.5]), false));
        // The open one cannot be deleted; the other goes with its folder and does not come back.
        w.delete(1).unwrap();
        assert_eq!(w.list.len(), 2);
        let folder = root.join("saves/56f4");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("game.txt"), "x").unwrap();
        w.delete(0).unwrap();
        assert!(!folder.exists() && root.join("saves").exists());
        assert_eq!(open().list, [now]);
        // Whatever was still to be deleted is, at the next start at the latest.
        assert_eq!(std::fs::read_dir(root.join("saves")).unwrap().count(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
