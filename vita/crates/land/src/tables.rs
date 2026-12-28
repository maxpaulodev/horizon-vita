//! The folder the generator works from: a part of what `horizon-prepare` makes of the player's own game, cut down to
//! what a console has the memory and the patience to read.
use horizon_vita_core::format::Tint;
use horizon_vita_core::rules::FILES;
use horizon_world::level::Behaviours;
use horizon_world::registry::BlockRegistry;
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) fn registry(root: &Path) -> Result<&'static BlockRegistry, String> {
    if let Ok(bytes) = std::fs::read(root.join(FILES[0])) {
        return Ok(Box::leak(Box::new(Behaviours::travelled_registry(&bytes).map_err(|e| format!("{}: {e}", FILES[0]))?)));
    }
    let bytes = std::fs::read(root.join("facts.json")).map_err(|e| format!("facts.json: {e}"))?;
    let (registry, _) = BlockRegistry::from_facts_json_bytes(&bytes).map_err(|e| format!("facts.json: {e}"))?;
    // The generator borrows it for as long as the program runs.
    Ok(Box::leak(Box::new(registry)))
}

/// Grass, leaves and water of each biome by its name.
pub type Tints = BTreeMap<String, Tint>;
pub(crate) const PLAINS: Tint = [[145, 189, 89], [119, 171, 47], [63, 118, 228]];

pub fn tints(root: &Path) -> Result<Tints, String> {
    let text = std::fs::read_to_string(root.join("tints.json")).map_err(|e| format!("tints.json: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("tints.json: {e}"))
}

/// Whether a folder has tables for new land.
pub fn there(root: &Path) -> bool {
    (root.join(FILES[0]).is_file() || root.join("facts.json").is_file()) && root.join("tints.json").is_file()
}

/// Makes the folder for the console from a finished preparation (`horizon-prepare --prepare`).
#[cfg(not(target_os = "vita"))]
pub fn make(prepared: &Path, out: &Path, tints: &Tints) -> Result<(), String> {
    use std::fs;
    let e = |what: &'static str| move |e: std::io::Error| format!("{what}: {e}");
    let bundle = prepared.join("worldgen");
    fs::create_dir_all(out.join("worldgen/blocks")).map_err(e("worldgen"))?;
    // Every state of the game and the rules of its blocks, in the form the console reads.
    let registry = registry(prepared)?;
    let rules = Behaviours::load(registry, prepared).and_then(|b| b.to_travel(registry)).map_err(e("the rules of blocks"))?;
    for (name, bytes) in FILES.iter().zip(rules) {
        fs::write(out.join(name), bytes).map_err(e("the rules of blocks"))?;
    }
    let _ = fs::remove_file(out.join("facts.json"));
    // Every bundle but the block tables, which travel as one file, without the spaces between.
    for dir in ["", "biome_parameters", "blocks"] {
        fs::create_dir_all(out.join("worldgen").join(dir)).map_err(e("worldgen"))?;
        for f in fs::read_dir(bundle.join(dir)).map_err(e("worldgen"))? {
            let f = f.map_err(e("worldgen"))?;
            if f.path().extension().is_some_and(|x| x == "json") {
                let v: serde_json::Value = serde_json::from_slice(&fs::read(f.path()).map_err(e("worldgen"))?).map_err(|e| format!("{}: {e}", f.path().display()))?;
                fs::write(out.join("worldgen").join(dir).join(f.file_name()), v.to_string()).map_err(e("worldgen"))?;
            }
        }
    }
    fs::write(out.join("worldgen/blocks/tables.bin"), horizon_world::worldgen::tables_to_travel(&bundle.join("blocks"), registry).map_err(e("tables.bin"))?).map_err(e("tables.bin"))?;
    // The buildings, in one file too: they are read one by one as they are needed.
    let stage = std::env::temp_dir().join(format!("horizon-vita-land-{}", std::process::id()));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(stage.join("worldgen")).map_err(e("stage"))?;
    fs::copy(prepared.join("horizon-resources.json"), stage.join("horizon-resources.json")).map_err(e("horizon-resources.json"))?;
    copy(&bundle.join("structure"), &stage.join("worldgen/structure")).map_err(e("structure"))?;
    // The folders it wants to find, though nothing here reads them.
    for d in ["data", "assets"] {
        fs::create_dir_all(stage.join(d)).map_err(e("stage"))?;
    }
    horizon_core::prepared_files::write_to_travel(&stage).map_err(e("horizon-data.bin"))?;
    for f in ["horizon-resources.json", "horizon-data.bin"] {
        fs::copy(stage.join(f), out.join(f)).map_err(e("horizon-data.bin"))?;
    }
    let _ = fs::remove_dir_all(&stage);
    fs::write(out.join("tints.json"), serde_json::to_string(tints).map_err(|e| e.to_string())?).map_err(e("tints.json"))
}
#[cfg(not(target_os = "vita"))]
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for f in std::fs::read_dir(from)? {
        let f = f?;
        if f.file_type()?.is_dir() { copy(&f.path(), &to.join(f.file_name()))? } else { std::fs::copy(f.path(), to.join(f.file_name())).map(|_| ())? }
    }
    Ok(())
}
