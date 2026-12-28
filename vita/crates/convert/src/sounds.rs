//! The game's sounds, from the player's own copy: `.minecraft/assets` has them under names that are sums.
use crate::facts::bare;
use horizon_vita_core::mobs::Species;
use horizon_vita_core::recordings::{Book, Clip, Take, Tone, squeeze};
use horizon_vita_ogg::Ogg;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Samples a second in the file: as much as the console's speaker gives back.
const RATE: u32 = 24000;
/// What is taken along besides what every block is walked on, dug and placed with: names that begin so.
const WANTED: [&str; 106] = [
    "ambient.cave", "ambient.underwater.enter", "ambient.underwater.exit", "enchant.thorns", "item.", "ui.", "weather.rain",
    // Blocks that do something.
    "block.anvil.", "block.bamboo_wood_", "block.barrel.", "block.beehive.", "block.bell.", "block.blastfurnace.", "block.brewing_stand.", "block.bubble_column.", "block.campfire.", "block.cherry_wood_", "block.chest.", "block.composter.",
    "block.copper_door.", "block.copper_trapdoor.", "block.dispenser.", "block.enchantment_table.", "block.fence_gate.", "block.fire.", "block.furnace.", "block.iron_door.", "block.iron_trapdoor.", "block.lava.", "block.lever.", "block.metal_pressure_plate.",
    "block.nether_wood_", "block.note_block.", "block.piston.", "block.pumpkin.", "block.redstone_torch.", "block.smoker.", "block.stone_button.", "block.stone_pressure_plate.", "block.sweet_berry_bush.", "block.tripwire.", "block.water.", "block.wooden_",
    "block.creaking_heart.", "block.sculk_shrieker.", "block.trial_spawner.", "block.sculk.",
    "block.big_dripleaf.", "block.brittle_ice.", "block.cake.", "block.candle.", "block.comparator.", "block.copper_bulb.", "block.deadbush.", "block.dried_ghast.", "block.dry_grass.", "block.ender_chest.", "block.eyeblossom.", "block.firefly_bush.",
    "block.pointed_dripstone.", "block.portal.ambient", "block.potent_sulfur.", "block.respawn_anchor.", "block.sculk_sensor.", "block.shelf.", "block.shulker_box.", "block.sniffer_egg.", "block.sponge.", "block.wet_sponge.", "block.sculk_catalyst.",
    // Who and what moves about besides the mobs, which are all taken.
    "entity.arrow.", "entity.boat.", "entity.evoker_fangs.", "entity.experience_", "entity.fish", "entity.generic.", "entity.item.", "entity.lightning_bolt.", "entity.player.", "entity.snowball.", "entity.splash_potion.", "entity.tnt.",
    "block.amethyst_block.", "block.beacon.", "block.chiseled_bookshelf.", "block.decorated_pot.", "block.grindstone.", "block.sign.", "block.smithing_table.", "block.jukebox.",
    "entity.armor_stand.", "entity.cushion.", "entity.egg.", "entity.ice_ball.", "entity.ender_eye.", "entity.ender_pearl.", "entity.firework_rocket.", "entity.glow_item_frame.", "entity.lingering_potion.", "entity.minecart.", "entity.wind_charge.",
    "entity.painting.", "entity.item_frame.", "item.trident.hit", "entity.puffer_fish.", "block.cave_vines.",
];
/// Of those the ones that are never heard here.
const UNWANTED: [&str; 2] = ["ui.hud", "ui.toast"];
/// The old pieces of the game's own music, which it plays now and then.
const MUSIC: [&str; 12] = ["clark", "danny", "dry_hands", "haggstrom", "key", "living_mice", "mice_on_venus", "minecraft", "oxygene", "subwoofer_lullaby", "sweden", "wet_hands"];

/// The folder of assets, and what is where in it.
struct Assets {
    folder: PathBuf,
    index: Value,
}
impl Assets {
    /// Takes the newest list there is.
    fn open(folder: &Path) -> Result<Self, String> {
        let read = |e: std::io::Error| format!("{}: {e}", folder.display());
        let lists = std::fs::read_dir(folder.join("indexes")).map_err(read)?.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json"));
        let number = |p: &PathBuf| p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u32>().ok());
        let newest = lists.max_by_key(number).ok_or("no list of assets in indexes")?;
        let index = serde_json::from_slice(&std::fs::read(&newest).map_err(read)?).map_err(|e| e.to_string())?;
        Ok(Self { folder: folder.into(), index })
    }
    fn hash(&self, name: &str) -> Option<&str> {
        self.index["objects"][format!("minecraft/{name}")]["hash"].as_str()
    }
    fn path(&self, name: &str) -> Option<PathBuf> {
        let hash = self.hash(name)?;
        Some(self.folder.join("objects").join(&hash[..2]).join(hash))
    }
}

/// The records, each by the name its event has and where it is.
fn discs(all: &Value) -> Vec<(&str, String)> {
    let all = all.as_object().into_iter().flatten();
    all.filter_map(|(k, v)| Some((k.strip_prefix("music_disc.")?, format!("sounds/{}.ogg", bare(v["sounds"][0]["name"].as_str()?))))).collect()
}
/// An event's takes: their file, volume, pitch and weight. An event may stand for others.
fn takes(all: &Value, event: &str, deep: u8) -> Vec<(String, f32, f32, u8)> {
    let mut out = Vec::new();
    for s in all[event]["sounds"].as_array().into_iter().flatten() {
        let name = bare(s.as_str().or_else(|| s["name"].as_str()).unwrap_or(""));
        let number = |k: &str| s[k].as_f64().unwrap_or(1.0) as f32;
        let (volume, pitch, weight) = (number("volume"), number("pitch"), number("weight").clamp(1.0, 255.0) as u8);
        if s["type"] == "event" {
            if deep < 4 {
                out.extend(takes(all, name, deep + 1).into_iter().map(|t| (t.0, t.1 * volume, t.2 * pitch, t.3.saturating_mul(weight))));
            }
        } else if s["stream"] != true {
            out.push((name.into(), volume, pitch, weight));
        }
    }
    out
}

/// How each kind of block sounds, and which blocks are of it: from what Horizon's preparer read out of the game.
fn tones(prepared: &Path) -> Result<(Vec<Tone>, HashMap<String, u16>), String> {
    let json = |f: &str| std::fs::read(prepared.join(f)).map_err(|e| format!("{f}: {e}")).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| format!("{f}: {e}")));
    let (states, facts) = (json("facts.json")?, json("gameplay-facts.json")?);
    let (mut tones, mut blocks): (Vec<Tone>, _) = (Vec::new(), HashMap::new());
    for (s, f) in states["states"].as_array().into_iter().flatten().zip(facts["states"].as_array().into_iter().flatten()) {
        let name = bare(s[0].as_str().unwrap_or(""));
        if name.is_empty() || blocks.contains_key(name) {
            continue;
        }
        let of = &f["sound"];
        let tone = Tone {
            volume: of["volume"].as_f64().unwrap_or(1.0) as f32,
            pitch: of["pitch"].as_f64().unwrap_or(1.0) as f32,
            events: ["break", "step", "place", "hit", "fall"].map(|k| bare(of[k]["id"].as_str().unwrap_or("")).to_string()),
        };
        let at = tones.iter().position(|t| *t == tone).unwrap_or_else(|| {
            tones.push(tone);
            tones.len() - 1
        });
        blocks.insert(name.to_string(), at as u16);
    }
    Ok((tones, blocks))
}

/// Makes `sounds.hvs` and the folder `music` in `out`. With `list` it only prints the files it would need, one
/// `hash name` a line.
pub fn build(prepared: &Path, assets: &Path, out: &Path, list: bool) -> Result<(), String> {
    let assets = Assets::open(assets)?;
    let find = |name: &str| assets.path(name).ok_or(format!("the list of assets has no {name}"));
    let all: Value = serde_json::from_slice(&std::fs::read(find("sounds.json")?).map_err(|e| format!("sounds.json: {e}"))?).map_err(|e| e.to_string())?;
    let (tones, blocks) = tones(prepared)?;
    let mut names: BTreeSet<&str> = all.as_object().into_iter().flat_map(|o| o.keys()).map(String::as_str).collect();
    let of_blocks: BTreeSet<&str> = tones.iter().flat_map(|t| &t.events).map(String::as_str).collect();
    let of_mobs: BTreeSet<&str> = Species::ALL.iter().flat_map(|s| s.kind().voice.into_iter().chain([s.kind().step])).collect();
    // What a mob says beyond its usual cries goes by its name.
    let mob = |n: &str| n.strip_prefix("entity.").and_then(|n| n.split('.').next()).is_some_and(|n| Species::by_name(n).is_some());
    names.retain(|n| of_blocks.contains(n) || of_mobs.contains(n) || (mob(n) || WANTED.iter().any(|w| n.starts_with(w))) && !UNWANTED.iter().any(|w| n.starts_with(w)));
    let mut events: Vec<(&str, Vec<_>)> = names.into_iter().map(|n| (n, takes(&all, n, 0))).filter(|e| !e.1.is_empty()).collect();
    events.iter_mut().for_each(|e| e.1.truncate(255));
    if list {
        let files: BTreeSet<String> = events.iter().flat_map(|e| &e.1).map(|t| format!("sounds/{}.ogg", t.0)).chain(MUSIC.iter().map(|m| format!("sounds/music/game/{m}.ogg"))).chain(discs(&all).into_iter().map(|d| d.1)).collect();
        files.iter().filter_map(|f| Some((f, assets.hash(f)?))).for_each(|(f, h)| println!("{h} {f}"));
        return Ok(());
    }
    let (mut book, mut data) = (Book { tones, blocks, ..Default::default() }, Vec::new());
    let mut clips: HashMap<&str, u16> = HashMap::new();
    let mut missing = 0;
    for (event, list) in &events {
        let mut kept = Vec::new();
        for (file, volume, pitch, weight) in list {
            if !clips.contains_key(file.as_str()) {
                let Ok(samples) = find(&format!("sounds/{file}.ogg")).and_then(|p| read(&p)) else {
                    missing += 1;
                    continue;
                };
                clips.insert(file, book.clips.len() as u16);
                book.clips.push(Clip { at: data.len() as u32, samples: samples.len() as u32, rate: RATE as u16 });
                data.extend(squeeze(&samples));
            }
            kept.push(Take { clip: clips[file.as_str()], volume: *volume, pitch: *pitch, weight: *weight });
        }
        book.events.insert(event.to_string(), kept);
    }
    if book.clips.is_empty() {
        return Err("none of the sounds are there; has the game been started once?".into());
    }
    let mut file = book.encode();
    file.extend(&data);
    Book::read(&mut &file[..]).map_err(|e| e.to_string())?;
    let write = |p: PathBuf, b: &[u8]| std::fs::write(&p, b).map_err(|e| format!("{}: {e}", p.display()));
    std::fs::create_dir_all(out.join("music")).map_err(|e| e.to_string())?;
    write(out.join("sounds.hvs"), &file)?;
    let mut music = 0;
    for m in MUSIC {
        if let Some(b) = assets.path(&format!("sounds/music/game/{m}.ogg")).and_then(|p| std::fs::read(p).ok()) {
            write(out.join("music").join(format!("{m}.ogg")), &b)?;
            music += 1;
        }
    }
    // Records are read as they play, each called as its event is.
    let mut records = 0;
    std::fs::create_dir_all(out.join("music/records")).map_err(|e| e.to_string())?;
    for (disc, file) in discs(&all) {
        if let Some(b) = assets.path(&file).and_then(|p| std::fs::read(p).ok()) {
            write(out.join("music/records").join(format!("{disc}.ogg")), &b)?;
            records += 1;
        }
    }
    let seconds: f64 = book.clips.iter().map(|c| c.samples as f64 / c.rate as f64).sum();
    println!("sounds.hvs: {} events, {} takes of {:.0} s together, {} kinds of blocks, {:.1} MB; {music} pieces of music and {records} records; {missing} files not found", book.events.len(), book.clips.len(), seconds, book.tones.len(), file.len() as f64 / 1e6);
    Ok(())
}

/// A recording as one channel at [`RATE`].
fn read(path: &Path) -> Result<Vec<i16>, String> {
    let mut ogg = Ogg::file(path)?;
    let mut wave = Vec::new();
    while ogg.next(|[l, r]| wave.push((l + r) / 2.0)) {}
    Ok(resample(&wave, ogg.rate, RATE).into_iter().map(|v| (v * 32767.0) as i16).collect())
}
/// Through a windowed sinc, which leaves out what the new rate cannot hold.
fn resample(wave: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return wave.to_vec();
    }
    const LOBES: f64 = 12.0;
    let step = from as f64 / to as f64;
    let cut = (1.0 / step).min(1.0) * 0.94;
    let reach = LOBES / cut;
    (0..(wave.len() as f64 / step) as usize).map(|i| {
        let mid = i as f64 * step;
        let (a, b) = ((mid - reach).ceil().max(0.0) as usize, ((mid + reach) as usize).min(wave.len() - 1));
        let sum: f64 = (a..=b).map(|j| {
            let x = j as f64 - mid;
            let p = std::f64::consts::PI * x * cut;
            let sinc = if p.abs() < 1e-9 { 1.0 } else { p.sin() / p };
            wave[j] as f64 * sinc * cut * (0.5 + 0.5 * (std::f64::consts::PI * x / reach).cos())
        }).sum();
        sum as f32
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_rate_keeps_low_tones_and_drops_what_it_cannot_hold() {
        let tone = |hz: f32| (0..44100).map(|i| (i as f32 / 44100.0 * hz * std::f32::consts::TAU).sin()).collect::<Vec<f32>>();
        let loud = |w: &[f32]| (w[2000..20000].iter().map(|v| v * v).sum::<f32>() / 18000.0).sqrt();
        let low = resample(&tone(1000.0), 44100, 24000);
        assert_eq!(low.len(), 24000);
        assert!((loud(&low) - 0.7071).abs() < 0.01, "{}", loud(&low));
        assert!(loud(&resample(&tone(15000.0), 44100, 24000)) < 0.01);
    }
    #[test]
    fn events_that_stand_for_others_are_followed() {
        let all = serde_json::json!({"a": {"sounds": ["x", {"name": "minecraft:b", "type": "event", "volume": 0.5}, {"name": "long", "stream": true}]}, "b": {"sounds": [{"name": "y", "pitch": 2.0, "weight": 3}]}});
        assert_eq!(takes(&all, "a", 0), [("x".to_string(), 1.0, 1.0, 1), ("y".to_string(), 0.5, 2.0, 3)]);
    }
}
