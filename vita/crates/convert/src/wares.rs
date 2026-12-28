//! What the game says of every item and every enchantment, as lines of text for `horizon_vita_core::wares`.
use crate::facts::{Data, bare};
use horizon_assets::zip::Zip;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

/// `ContextIntProvider`, with everything conditional as it is in an ordinary furnace.
fn number(data: &Data, v: &Value) -> i32 {
    let v = match v.as_str() {
        Some(name) => data.json(&format!("data/minecraft/context_int_provider/{}.json", bare(name))),
        None => v.clone(),
    };
    if let Some(n) = v.as_i64() {
        return n as i32;
    }
    match bare(v["type"].as_str().unwrap_or("")) {
        "div" => number(data, &v["left"]) / number(data, &v["right"]).max(1),
        "conditional" => number(data, &v["on_false"]),
        _ => 0,
    }
}
fn names(zip: &Zip, folder: &str) -> Vec<String> {
    let at = format!("data/minecraft/{folder}/");
    let mut l: Vec<String> = zip.names().filter_map(|n| Some(n.strip_prefix(&at)?.strip_suffix(".json")?.to_string())).collect();
    l.sort();
    l
}

pub fn enchants(zip: &Zip) -> Vec<String> {
    names(zip, "enchantment")
}

pub fn lines(zip: &Zip, items: &BTreeMap<String, Value>, jar_sherds: &[(String, String)]) -> String {
    let data = Data(zip);
    let mut o = String::new();
    let known: HashSet<&str> = items.keys().map(|k| bare(k)).collect();
    // A tag's items in its order, or the one or the ones that are named.
    let set = |v: &Value| -> Vec<String> {
        let one = |s: &str| match s.strip_prefix('#') {
            Some(t) => data.listed("item", t),
            None => vec![bare(s).to_string()],
        };
        match v {
            Value::String(s) => one(s),
            Value::Array(l) => l.iter().filter_map(Value::as_str).flat_map(one).collect(),
            _ => Vec::new(),
        }
    };
    let all = enchants(zip);
    let marks: Vec<(char, Vec<String>)> = [('t', "in_enchanting_table"), ('c', "curse"), ('r', "treasure"), ('l', "on_random_loot"), ('d', "tradeable"), ('p', "double_trade_price"), ('m', "on_mob_spawn_equipment"), ('v', "on_traded_equipment")].map(|(c, t)| (c, data.listed("enchantment", t))).into();
    let (mut takes, mut first): (HashMap<String, Vec<usize>>, HashMap<String, Vec<usize>>) = Default::default();
    for (i, name) in all.iter().enumerate() {
        let e = data.json(&format!("data/minecraft/enchantment/{name}.json"));
        let n = |v: &Value, or: i64| v.as_i64().unwrap_or(or);
        let mut not: Vec<String> = match e["exclusive_set"].as_str() {
            Some(s) if s.starts_with('#') => data.listed("enchantment", &s[1..]),
            Some(s) => vec![bare(s).into()],
            None => e["exclusive_set"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(|s| bare(s).to_string())).collect(),
        };
        not.retain(|o| o != name);
        let flags: String = marks.iter().filter(|m| m.1.contains(name)).map(|m| m.0).collect();
        writeln!(o, "e {name} {} {} {} {} {} {} {} -{flags} {}", n(&e["max_level"], 1), n(&e["weight"], 1), n(&e["min_cost"]["base"], 0), n(&e["min_cost"]["per_level_above_first"], 0), n(&e["max_cost"]["base"], 0), n(&e["max_cost"]["per_level_above_first"], 0), n(&e["anvil_cost"], 1), not.join(",")).unwrap();
        for item in set(&e["supported_items"]) {
            takes.entry(item).or_default().push(i);
        }
        for item in set(if e["primary_items"].is_null() { &e["supported_items"] } else { &e["primary_items"] }) {
            first.entry(item).or_default().push(i);
        }
    }
    for (kind, folder) in [("materials", "trim_material"), ("trims", "trim_pattern"), ("patterns", "banner_pattern")] {
        writeln!(o, "l {kind} {}", names(zip, folder).join(" ")).unwrap();
    }
    writeln!(o, "l sherds {}", jar_sherds.iter().map(|s| s.0.as_str()).collect::<Vec<_>>().join(" ")).unwrap();
    // Those a loom offers without a pattern item, in the order it does.
    writeln!(o, "l loom {}", data.listed("banner_pattern", "no_item_required").join(" ")).unwrap();
    for n in names(zip, "instrument") {
        let v = data.json(&format!("data/minecraft/instrument/{n}.json"));
        writeln!(o, "h {n} {} {} {}", bare(v["sound_event"].as_str().unwrap_or("")), v["range"].as_f64().unwrap_or(256.0), (v["use_duration"].as_f64().unwrap_or(7.0) * 20.0) as i32).unwrap();
    }
    for n in names(zip, "painting_variant") {
        let v = data.json(&format!("data/minecraft/painting_variant/{n}.json"));
        let usual = data.listed("painting_variant", "placeable").contains(&n);
        writeln!(o, "p {n} {} {} {}", v["width"], v["height"], usual as u8).unwrap();
    }
    // What is brewed, forged and dyed: `data/minecraft/recipe`.
    let one = |v: &Value| bare(v.as_str().or(v["item"].as_str()).or(v["id"].as_str()).unwrap_or("")).to_string();
    let all_names: Vec<String> = zip.names().filter(|n| n.starts_with("data/minecraft/recipe/") && n.ends_with(".json")).map(String::from).collect();
    for n in &all_names {
        let v = data.json(n);
        match bare(v["type"].as_str().unwrap_or("")) {
            "brewing" => {
                let potion = |v: &Value| bare(v["potion_contents"]["potions"].as_str().or(v["components"]["minecraft:potion_contents"]["potion"].as_str()).unwrap_or("-")).to_string();
                writeln!(o, "b {} {} {} {} {}", one(&v["input"]), potion(&v["input"]), set(if v["reagent"].is_object() { &v["reagent"]["item"] } else { &v["reagent"] }).join(","), one(&v["output"]), potion(&v["output"])).unwrap();
            }
            "smithing_transform" => writeln!(o, "g {} {} {} {}", one(&v["template"]), set(&v["base"]).join(","), set(&v["addition"]).join(","), one(&v["result"])).unwrap(),
            "smithing_trim" => writeln!(o, "g {} {} {} !{}", one(&v["template"]), set(&v["base"]).join(","), set(&v["addition"]).join(","), one(&v["pattern"])).unwrap(),
            "crafting_transmute" => writeln!(o, "u {} {} {}", set(&v["input"]).join(","), set(&v["material"]).join(","), one(&v["result"])).unwrap(),
            "crafting_dye" => writeln!(o, "v {}", set(&v["target"]).join(",")).unwrap(),
            _ => {}
        }
    }
    for (id, c) in items {
        let name = bare(id);
        let c = |k: &str| &c[&format!("minecraft:{k}")];
        let mut l = format!("i {name}");
        let mut put = |k: &str, v: String| write!(l, " {k}={v}").unwrap();
        let n = |v: &Value, or: f64| v.as_f64().unwrap_or(or);
        put("m", n(c("max_stack_size"), 64.0).to_string());
        if let Some(d) = c("max_damage").as_i64() {
            put("d", d.to_string());
        }
        if let Some(r) = ["common", "uncommon", "rare", "epic"].iter().position(|r| c("rarity") == r).filter(|&r| r > 0) {
            put("r", r.to_string());
        }
        if c("food").is_object() {
            put("f", format!("{},{},{}", c("food")["nutrition"], c("food")["saturation"], (c("food")["can_always_eat"] == true) as u8));
        }
        let eaten = c("consumable");
        if eaten.is_object() {
            put("c", format!("{},{}", (n(&eaten["consume_seconds"], 1.6) * 20.0) as i32, eaten["animation"].as_str().unwrap_or("eat")));
            for e in eaten["on_consume_effects"].as_array().into_iter().flatten() {
                match bare(e["type"].as_str().unwrap_or("")) {
                    "apply_effects" => {
                        let list = e["effects"].as_array().into_iter().flatten().map(|f| format!("{}:{}:{}", bare(f["id"].as_str().unwrap_or("")), n(&f["duration"], 1.0), n(&f["amplifier"], 0.0)));
                        put("fx", format!("{}/{}", n(&e["probability"], 1.0), list.collect::<Vec<_>>().join(",")));
                    }
                    "remove_effects" => put("cure", bare(e["effects"].as_str().unwrap_or("")).into()),
                    "clear_all_effects" => put("cure", "all".into()),
                    "teleport_randomly" => put("jump", n(&e["diameter"], 16.0).to_string()),
                    _ => {}
                }
            }
        }
        if let Some(b) = c("use_remainder")["id"].as_str() {
            put("b", bare(b).into());
        }
        if let Some(s) = c("use_cooldown")["seconds"].as_f64() {
            put("w", ((s * 20.0) as i32).to_string());
        }
        let mut armor = [0.0; 4];
        for m in c("attribute_modifiers").as_array().into_iter().flatten() {
            let v = n(&m["amount"], 0.0);
            match bare(m["type"].as_str().unwrap_or("")) {
                "attack_damage" => put("a", (v + 1.0).to_string()),
                "attack_speed" => put("s", format!("{:.4}", 20.0 / (4.0 + v))),
                "armor" => armor[0] = v,
                "armor_toughness" => armor[1] = v,
                "knockback_resistance" => armor[2] = v,
                _ => {}
            }
        }
        let worn = c("equippable");
        if let Some(slot) = worn["slot"].as_str() {
            put("q", format!("{slot},{},{},{:.3},{}", armor[0], armor[1], armor[2], bare(worn["equip_sound"].as_str().unwrap_or("item.armor.equip_generic"))));
        }
        if let Some(h) = c("weapon").as_object() {
            put("h", h.get("item_damage_per_attack").and_then(Value::as_i64).unwrap_or(1).to_string());
        }
        if let Some(v) = c("enchantable")["value"].as_i64() {
            put("e", v.to_string());
        }
        if c("cooking_fuel").is_object() {
            put("u", number(&data, &c("cooking_fuel")["burn_time"]).to_string());
        }
        if let Some(j) = c("jukebox_playable").as_str() {
            let v = data.json(&format!("data/minecraft/jukebox_song/{}.json", bare(j)));
            put("j", format!("{},{},{}", bare(v["sound_event"].as_str().unwrap_or("")), (n(&v["length_in_seconds"], 0.0) * 20.0) as i32, v["comparator_output"]));
        }
        if let Some(t) = c("provides_trim_material").as_str() {
            put("t", bare(t).into());
        }
        if let Some(t) = c("provides_banner_patterns").as_str() {
            put("y", data.listed("banner_pattern", t.trim_start_matches('#')).join(","));
        }
        if c("damage_resistant")["types"] == "#minecraft:is_fire" {
            put("z", "1".into());
        }
        let mends: Vec<String> = set(&c("repairable")["items"]).into_iter().filter(|r| known.contains(r.as_str())).collect();
        if !mends.is_empty() {
            put("x", mends.join(","));
        }
        let list = |l: Option<&Vec<usize>>| l.into_iter().flatten().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        if takes.contains_key(name) {
            put("n", list(takes.get(name)));
            put("o", list(first.get(name)));
        }
        o += &l;
        o.push('\n');
    }
    o
}
