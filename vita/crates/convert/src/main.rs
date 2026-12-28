//! Prepares `world.hvw` and `game.hvp` for the Vita.
mod atlas;
mod classfile;
mod coded;
mod demo;
mod facts;
mod java;
mod land;
mod pack;
mod sounds;
mod wares;

use horizon_vita_core::format::{self, Column, Header};
use std::path::{Path, PathBuf};

const USAGE: &str = "Prepares a world for Horizon Vita.

  horizon-vita-convert world <world folder> <game jar> <out.hvw> [--center X Z] [--radius CHUNKS]
      Part of your own world. The jar is your game's: .minecraft/versions/<version>/<version>.jar
      The radius is 24 unless given; the centre is the world's spawn.

  horizon-vita-convert land <prepared folder> <game jar> <out folder> [--seed N] [--center X Z] [--radius CHUNKS]
      Minecraft's own land: world.hvw, and the tables from which the console makes the rest as you walk.
      The prepared folder is what Horizon's horizon-prepare makes of your game.

  horizon-vita-convert demo <out.hvw> [--size CHUNKS] [--jar <game jar>]
      The demo world that comes with the game; with a jar, in that game's textures and with many more blocks.

  horizon-vita-convert pack <game jar> <prepared folder> <out.hvp>
      The mobs, items, recipes, screens and font of your own game.

  horizon-vita-convert sounds <prepared folder> <assets folder> <out folder> [--list]
      The sounds and some music of your own game: sounds.hvs and the folder music. The assets are .minecraft/assets.
      With --list it only names the files it would read.

Copy the files to ux0:data/HorizonVita/, as world.hvw and game.hvp. What is made from a jar is for your own use only.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str, i: usize| args.iter().position(|a| a == name).and_then(|p| args.get(p + i)).and_then(|v| v.parse::<i32>().ok());
    let result = match (args.first().map(String::as_str), args.len()) {
        (Some("demo"), 2..) => demo::build(after("--size", 1).unwrap_or(32).clamp(8, 128), args.iter().position(|a| a == "--jar").and_then(|p| args.get(p + 1)).map(Path::new)).and_then(|w| save(w, &args[1])),
        (Some("world"), 4..) => java::build(&java::Options {
            world: PathBuf::from(&args[1]),
            jar: PathBuf::from(&args[2]),
            center: after("--center", 1).zip(after("--center", 2)),
            radius: after("--radius", 1).unwrap_or(24).clamp(2, 128),
        })
        .and_then(|w| save(w, &args[3])),
        (Some("land"), 4..) => {
            let out = Path::new(&args[3]);
            // Unless another is asked for: a village by the sea, with a forest, a swamp and hills around it.
            let seed = args.iter().position(|a| a == "--seed").and_then(|p| args.get(p + 1)).and_then(|v| v.parse().ok()).unwrap_or(960);
            let o = land::Options { prepared: PathBuf::from(&args[1]), jar: PathBuf::from(&args[2]), seed, center: after("--center", 1).zip(after("--center", 2)), radius: after("--radius", 1).unwrap_or(20).clamp(4, 128), tables: out.join("land") };
            land::build(&o).and_then(|w| save(w, &out.join("world.hvw").to_string_lossy()))
        }
        (Some("pack"), 4..) => pack::build(Path::new(&args[1]), Path::new(&args[2])).and_then(|p| {
            let bytes = p.encode();
            horizon_vita_core::pack::Pack::decode(&bytes).map_err(|e| e.to_string())?;
            println!("{}: {} models, {} skins, {} motions, {} biomes, {} items, {} flat blocks, {} recipes, {} for the fire and the saw, {:.1} KB", args[3], p.models.len(), p.skins.len(), p.motions.len(), p.biomes.len(), p.items.len(), p.flat.len(), p.recipes.len(), p.cooking.len(), bytes.len() as f64 / 1e3);
            std::fs::write(&args[3], bytes).map_err(|e| format!("{}: {e}", args[3]))
        }),
        (Some("sounds"), 4..) => sounds::build(Path::new(&args[1]), Path::new(&args[2]), Path::new(&args[3]), args.iter().any(|a| a == "--list")),
        _ => Err(USAGE.into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn save((header, columns): (Header, Vec<Column>), path: &str) -> Result<(), String> {
    let (states, atlas) = (header.states.len(), header.atlas_size);
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let size = format::write(&mut std::io::BufWriter::new(file), header, &columns).map_err(|e| e.to_string())?;
    println!("{path}: {} chunks, {states} block states, a {atlas} pixel atlas, {:.1} MB", columns.len(), size as f64 / 1e6);
    Ok(())
}
