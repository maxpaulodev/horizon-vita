//! Prepares `world.hvw` for the Vita.
mod atlas;
mod demo;
mod java;
mod light;

use horizon_vita_core::format::{self, Column, Header};
use std::path::PathBuf;

const USAGE: &str = "Prepares a world for Horizon Vita.

  horizon-vita-convert world <world folder> <game jar> <out.hvw> [--center X Z] [--radius CHUNKS]
      Part of your own world. The jar is your game's: .minecraft/versions/<version>/<version>.jar
      The radius is 24 unless given; the centre is the world's spawn.

  horizon-vita-convert demo <out.hvw> [--size CHUNKS]
      The demo world that comes with the game.

Copy the file to ux0:data/HorizonVita/world.hvw.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str, i: usize| args.iter().position(|a| a == name).and_then(|p| args.get(p + i)).and_then(|v| v.parse::<i32>().ok());
    let result = match (args.first().map(String::as_str), args.len()) {
        (Some("demo"), 2..) => demo::build(after("--size", 1).unwrap_or(32).clamp(8, 128)).and_then(|w| save(w, &args[1])),
        (Some("world"), 4..) => java::build(&java::Options {
            world: PathBuf::from(&args[1]),
            jar: PathBuf::from(&args[2]),
            center: after("--center", 1).zip(after("--center", 2)),
            radius: after("--radius", 1).unwrap_or(24).clamp(2, 128),
        })
        .and_then(|w| save(w, &args[3])),
        _ => Err(USAGE.into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn save((header, columns): (Header, Vec<Column>), path: &str) -> Result<(), String> {
    let states = header.states.len();
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let size = format::write(&mut std::io::BufWriter::new(file), header, &columns).map_err(|e| e.to_string())?;
    println!("{path}: {} chunks, {states} block states, {:.1} MB", columns.len(), size as f64 / 1e6);
    Ok(())
}
