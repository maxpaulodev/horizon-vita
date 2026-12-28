//! What the game's data says of blocks and items: how hard they are, which tool digs them, what they leave, and what
//! can be made of what. Hardness is read from the code that lists the blocks, the rest from its data files.
use crate::classfile::{Step, steps};
use horizon_assets::zip::Zip;
use horizon_vita_core::blocks::Tool;
use horizon_vita_core::loot::{Count, Entry, Pool, When};
use horizon_vita_core::deals::TRADER;
use horizon_vita_core::looks::{TRADES, TYPES};
use horizon_vita_core::pack::{Bargain, Cook, Cooking, Fact, Written};
use horizon_vita_core::recipes::NONE;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

pub fn bare(s: &str) -> &str {
    s.trim_start_matches("minecraft:")
}
pub struct Data<'a>(pub &'a Zip);
impl Data<'_> {
    pub fn json(&self, path: &str) -> Value {
        self.0.read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    /// All a tag holds, the tags in it too.
    fn tag(&self, kind: &str, name: &str, out: &mut Vec<String>) {
        for v in self.json(&format!("data/minecraft/tags/{kind}/{}.json", bare(name)))["values"].as_array().into_iter().flatten() {
            let Some(v) = v.as_str().or_else(|| v["id"].as_str()) else { continue };
            match v.strip_prefix('#') {
                Some(t) => self.tag(kind, t, out),
                None => out.push(bare(v).into()),
            }
        }
    }
    fn tagged(&self, kind: &str, name: &str) -> HashSet<String> {
        let mut out = Vec::new();
        self.tag(kind, name, &mut out);
        out.into_iter().collect()
    }
}

/// Hardness, and whether the right tool is needed, of every block with a field of its own.
fn hardness(jar: &Zip) -> Result<HashMap<String, (f32, bool)>, String> {
    const BLOCKS: &str = "net/minecraft/world/level/block/Blocks";
    let class = steps(jar, BLOCKS)?;
    let mut out: HashMap<String, (f32, bool)> = HashMap::new();
    /// What a run of code says, helpers of the class followed.
    fn run(class: &HashMap<(String, String), Vec<Step>>, code: &[Step], out: &mut HashMap<String, (f32, bool)>, deep: u8) -> (f32, bool) {
        let (mut now, mut floats, mut last) = ((0.0, false), Vec::new(), String::new());
        for s in code {
            match s {
                Step::Float(v) => floats.push(*v),
                Step::Get(class, field) if class.ends_with("/Blocks") => last = field.to_lowercase(),
                Step::Get(..) => {}
                Step::Call(owner, name, kind) => {
                    let n = floats.len();
                    match (name.as_str(), kind.as_str()) {
                        ("strength", k) if k.starts_with("(FF)") && n > 1 => now.0 = floats[n - 2],
                        ("strength" | "destroyTime", _) if n > 0 => now.0 = floats[n - 1],
                        ("instabreak", _) => now.0 = 0.0,
                        ("indestructible", _) => now.0 = -1.0,
                        ("requiresCorrectToolForDrops", _) => now.1 = true,
                        ("ofFullCopy" | "ofLegacyCopy", _) => now = out.get(&last).copied().unwrap_or(now),
                        // Helpers that take a block to be like, and those that make properties of nothing.
                        _ if owner.ends_with("/Blocks") && deep < 4 => {
                            if kind.contains("Lnet/minecraft/world/level/block/Block;") && kind.starts_with("(") && !last.is_empty() && !name.starts_with("lambda") && kind.split(')').next().is_some_and(|a| a.contains("level/block/Block;")) {
                                now = out.get(&last).copied().unwrap_or(now);
                            } else if kind.ends_with("Properties;") && let Some(code) = class.get(&(name.clone(), kind.clone())) {
                                now = run(class, code, out, deep + 1);
                            }
                        }
                        _ => {}
                    }
                    floats.clear();
                }
                Step::Put(field) => {
                    out.insert(field.to_lowercase(), now);
                    (now, last) = ((0.0, false), String::new());
                    floats.clear();
                }
            }
        }
        now
    }
    let code = class.get(&("<clinit>".to_string(), "()V".to_string())).ok_or("the list of blocks has no code")?;
    run(&class, code, &mut out, 0);
    if out.get("stone") != Some(&(1.5, true)) || out.get("dirt") != Some(&(0.5, false)) {
        return Err("the list of blocks is not of the known shape".into());
    }
    Ok(out)
}
/// Blocks that are made sixteen or eight at a time have no field of their own.
fn by_kind(name: &str) -> (f32, bool) {
    let ends = |e: &str| name.ends_with(e);
    match name {
        _ if ends("_carpet") => (0.1, false),
        _ if name.contains("_wool") => (0.8, false),
        _ if ends("glazed_terracotta") => (1.4, true),
        _ if name.contains("terracotta") => (1.25, true),
        _ if ends("concrete_powder") => (0.5, false),
        _ if name.contains("concrete") => (1.8, true),
        _ if ends("glass") || ends("glass_pane") => (0.3, false),
        _ if ends("_bed") => (0.2, false),
        _ if ends("candle") => (0.1, false),
        _ if ends("_lantern") => (3.5, true),
        _ if ends("copper_bars") || ends("copper_chain") => (5.0, true),
        _ if name.contains("copper") => (3.0, true),
        _ => (1.0, false),
    }
}

fn condition(v: &Value) -> When {
    if v.is_null() {
        return When::Always;
    }
    if let Some(s) = v.as_str() {
        return match bare(s) {
            "tool/can_shear" => When::Shears,
            _ => When::Never,
        };
    }
    if let Some(l) = v.as_array() {
        return When::All(l.iter().map(condition).collect());
    }
    let terms = || v["terms"].as_array().into_iter().flatten().map(condition).collect::<Vec<_>>();
    let chance = |v: &Value| v.as_f64().map_or(When::Never, |c| When::Chance(c as f32));
    let word = |v: &Value| v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string());
    match bare(v["type"].as_str().unwrap_or("")) {
        "any_of" => match terms().into_iter().filter(|t| *t != When::Never).collect::<Vec<_>>() {
            l if l.is_empty() => When::Never,
            mut l if l.len() == 1 => l.remove(0),
            l => When::Any(l),
        },
        "all_of" => match terms().into_iter().filter(|t| *t != When::Always).collect::<Vec<_>>() {
            l if l.is_empty() => When::Always,
            l if l.contains(&When::Never) => When::Never,
            mut l if l.len() == 1 => l.remove(0),
            l => When::All(l),
        },
        "inverted" => match condition(&v["term"]) {
            When::Never => When::Always,
            When::Always => When::Never,
            t => When::Not(Box::new(t)),
        },
        "match_block" => When::Is(v["state"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), word(v))).collect()),
        "survives_explosion" | "location_check" => When::Always,
        "table_bonus" => chance(&v["chances"][0]),
        "random_chance" => chance(&v["chance"]),
        "random_chance_with_enchanted_bonus" => chance(&v["unenchanted_chance"]),
        "killed_by_player" => When::Is(vec![("player".into(), "true".into())]),
        "match_tool" => if v.to_string().contains("minecraft:shears") { When::Shears } else { When::Never },
        "entity_properties" => {
            let p = &v["predicate"];
            let Some(p) = p.as_object().filter(|_| v["entity"] == "this") else { return When::Never };
            let mut is = Vec::new();
            for (k, v) in p {
                match bare(k) {
                    "flags" if v["is_on_fire"].is_boolean() => is.push(("fire".to_string(), word(&v["is_on_fire"]))),
                    "components" if v["minecraft:sheep/color"].is_string() => is.push(("color".into(), word(&v["minecraft:sheep/color"]))),
                    "type_specific/sheep" => is.push(("sheared".into(), word(&v["sheared"]))),
                    _ => return When::Never,
                }
            }
            if is.is_empty() { When::Always } else { When::Is(is) }
        }
        _ => When::Never,
    }
}
fn count(v: &Value) -> Count {
    // Some are below nothing at times, so that often nothing comes.
    let n = |v: &Value, or: f64| v.as_f64().unwrap_or(or).clamp(-16.0, 64.0) as f32;
    match v["type"].as_str().map(bare) {
        Some("uniform") => Count::Between(n(&v["min"], 0.0), n(&v["max"], 1.0)),
        Some("binomial") => Count::Tries(n(&v["n"], 1.0) as u8, n(&v["p"], 0.5)),
        Some("constant") => Count::Between(n(&v["value"], 1.0), n(&v["value"], 1.0)),
        _ => Count::Between(n(v, 1.0), n(v, 1.0)),
    }
}
fn listed(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(l) => l.clone(),
        Value::Null => vec![],
        one => vec![one.clone()],
    }
}
/// `after`: what the pool it is in does to whatever comes out.
fn entry(data: &Data, v: &Value, after: &[Value]) -> Option<Entry> {
    let when = condition(&v["condition"]);
    if when == When::Never {
        return None;
    }
    match bare(v["type"].as_str()?) {
        "item" => {
            let (mut counts, mut smelts) = (Vec::new(), false);
            let list = listed(&v["modifier"]).into_iter().chain(after.iter().cloned());
            for m in list {
                let when = condition(&m["condition"]);
                match bare(m["type"].as_str().unwrap_or("")) {
                    "set_count" if when != When::Never => counts.push((when, m["add"] == true, count(&m["count"]))),
                    "apply_bonus" if m["formula"].as_str().is_some_and(|f| f.ends_with("binomial_with_bonus_count")) => {
                        let p = &m["parameters"];
                        counts.push((when, true, Count::Tries(p["extra"].as_u64()? as u8, p["probability"].as_f64()? as f32)));
                    }
                    "furnace_smelt" => smelts = true,
                    _ => {}
                }
            }
            Some(Entry::Item { name: bare(v["name"].as_str()?).into(), when, counts, smelts })
        }
        "empty" => Some(Entry::Nothing),
        "alternatives" => Some(Entry::First(when, v["children"].as_array()?.iter().filter_map(|c| entry(data, c, after)).collect())),
        "loot_table" => {
            let inner = match v["value"].as_str() {
                Some(name) => data.json(&format!("data/minecraft/loot_table/{}.json", bare(name))),
                None => v["value"].clone(),
            };
            Some(Entry::Table(when, pools(data, &inner)))
        }
        _ => None,
    }
}
fn pools(data: &Data, table: &Value) -> Vec<Pool> {
    let all = table["pools"].as_array().into_iter().flatten().map(|p| (p, listed(&p["modifier"]))).map(|(p, after)| Pool {
        when: condition(&p["condition"]),
        rolls: count(&p["rolls"]),
        entries: p["entries"].as_array().into_iter().flatten().filter_map(|e| Some((e["weight"].as_u64().unwrap_or(1).min(9999) as u16, entry(data, e, &after)?))).collect(),
    });
    all.filter(|p| p.when != When::Never && !p.entries.is_empty()).collect()
}
/// What lies in the chests of the game's buildings, by the tables' names.
pub fn chests(data: &Data) -> Vec<(String, Vec<Pool>)> {
    let names = data.0.names().filter_map(|n| n.strip_prefix("data/minecraft/loot_table/")?.strip_suffix(".json")).filter(|n| n.starts_with("chests/"));
    names.map(|n| (n.to_string(), pools(data, &data.json(&format!("data/minecraft/loot_table/{n}.json"))))).filter(|t| !t.1.is_empty()).collect()
}
pub fn spoils(data: &Data, mob: &str) -> Vec<Pool> {
    pools(data, &data.json(&format!("data/minecraft/loot_table/entities/{mob}.json")))
}

pub fn facts(data: &Data, blocks: &[String]) -> Result<Vec<Fact>, String> {
    let known = hardness(data.0)?;
    let tools: Vec<(Tool, HashSet<String>)> = [(Tool::Pickaxe, "pickaxe"), (Tool::Axe, "axe"), (Tool::Shovel, "shovel"), (Tool::Hoe, "hoe")].map(|(t, n)| (t, data.tagged("block", &format!("mineable/{n}")))).into();
    let tiers: Vec<HashSet<String>> = ["stone", "iron", "diamond"].map(|t| data.tagged("block", &format!("needs_{t}_tool"))).into();
    Ok(blocks
        .iter()
        .map(|name| {
            let (hardness, needs_tool) = known.get(name).copied().filter(|k| k.0 != 0.0 || !name.contains("copper") || name.contains("torch")).unwrap_or_else(|| by_kind(name));
            // What hangs on a wall leaves what stands on the floor does.
            let table = name.replace("wall_torch", "torch");
            Fact {
                name: name.clone(),
                hardness,
                needs_tool,
                tool: tools.iter().find(|t| t.1.contains(name)).map_or(0, |t| t.0 as u8),
                tier: tiers.iter().rposition(|t| t.contains(name)).map_or(0, |i| i as u8 + 1),
                loot: pools(data, &data.json(&format!("data/minecraft/loot_table/blocks/{table}.json"))),
            }
        })
        .collect())
}

#[derive(Default)]
pub struct Cookbook {
    pub sets: Vec<Vec<String>>,
    pub recipes: Vec<Written>,
    pub cooking: Vec<Cooking>,
}
/// Every recipe whose parts and result this client knows; `known` in the order of the creative list.
pub fn cookbook(data: &Data, known: &[String]) -> Cookbook {
    let place: HashMap<&str, usize> = known.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
    let mut out = Cookbook::default();
    let mut sets: HashMap<Vec<String>, u16> = HashMap::new();
    let mut set = |v: &Value| -> Option<u16> {
        let mut names = BTreeSet::new();
        for v in v.as_array().map_or(vec![v], |l| l.iter().collect()) {
            let s = v.as_str().or_else(|| v["item"].as_str())?;
            match s.strip_prefix('#') {
                Some(t) => names.extend(data.tagged("item", t)),
                None => {
                    names.insert(bare(s).to_string());
                }
            }
        }
        let names: Vec<String> = names.into_iter().filter(|n| place.contains_key(n.as_str())).collect();
        let n = sets.len() as u16;
        (!names.is_empty()).then(|| *sets.entry(names).or_insert(n))
    };
    let mut files: Vec<&str> = data.0.names().filter(|n| n.starts_with("data/minecraft/recipe/") && n.ends_with(".json")).collect();
    files.sort_unstable();
    for f in files {
        let v = data.json(f);
        let result = &v["result"];
        let Some(makes) = result["id"].as_str().or_else(|| result.as_str()).map(|s| bare(s).to_string()).filter(|m| place.contains_key(m.as_str())) else { continue };
        let count = result["count"].as_u64().unwrap_or(1) as u8;
        let cooks = |kind, ticks| (kind, v["cookingtime"].as_u64().unwrap_or(ticks) as u16);
        let kind = match bare(v["type"].as_str().unwrap_or("")) {
            "crafting_shaped" => {
                let rows: Vec<&str> = v["pattern"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).collect();
                let wide = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
                let cells: Option<Vec<u16>> = rows.iter().flat_map(|r| r.chars().chain(std::iter::repeat(' ')).take(wide)).map(|c| if c == ' ' { Some(NONE) } else { set(&v["key"][c.to_string()]) }).collect();
                if let Some(cells) = cells.filter(|c| !c.is_empty()) {
                    out.recipes.push(Written { wide: wide as u8, high: rows.len() as u8, cells, makes, count });
                }
                continue;
            }
            "crafting_shapeless" => {
                let cells: Option<Vec<u16>> = v["ingredients"].as_array().into_iter().flatten().map(&mut set).collect();
                if let Some(cells) = cells.filter(|c| !c.is_empty()) {
                    out.recipes.push(Written { wide: 0, high: 0, cells, makes, count });
                }
                continue;
            }
            "smelting" => cooks(Cook::Furnace, 200),
            "blasting" => cooks(Cook::Blast, 100),
            "smoking" => cooks(Cook::Smoker, 100),
            "stonecutting" => (Cook::Stonecutter, 1),
            _ => continue,
        };
        if let Some(from) = set(&v["ingredient"]) {
            out.cooking.push(Cooking { kind: kind.0, from, makes, count, ticks: kind.1, worth: v["experience"].as_f64().unwrap_or(0.0) as f32 });
        }
    }
    // What one looks for is found where the creative list has it.
    out.recipes.sort_by_key(|r| place[r.makes.as_str()]);
    out.cooking.sort_by_key(|r| place[r.makes.as_str()]);
    let mut list: Vec<(Vec<String>, u16)> = sets.into_iter().collect();
    list.sort_by_key(|s| s.1);
    out.sets = list.into_iter().map(|s| s.0).collect();
    out
}

/// `trade_set`, `villager_trade`: what villagers and the wandering trader offer. Enchantments are not there yet: gear
/// comes without, and what is nothing without one, or needs a map or a potion of its own, is left out.
pub fn bargains(data: &Data, jar: &Zip) -> (Vec<Bargain>, Vec<(u8, u8, u8)>) {
    let (mut all, mut counts) = (Vec::new(), Vec::new());
    let mut sets: Vec<&str> = jar.names().filter_map(|n| n.strip_prefix("data/minecraft/trade_set/")?.strip_suffix(".json")).collect();
    sets.sort_unstable();
    for set in sets {
        let Some((who, level)) = set.split_once('/') else { continue };
        let (who, level) = match (TRADES.iter().position(|t| *t == who), level) {
            (Some(w), l) => (w as u8, l.trim_start_matches("level_").parse().unwrap_or(0)),
            // In the order he lays them out.
            (None, "buying") => (TRADER, 1),
            (None, "uncommon") => (TRADER, 2),
            (None, "common") => (TRADER, 3),
            _ => continue,
        };
        let j = data.json(&format!("data/minecraft/trade_set/{set}.json"));
        counts.push((who, level, j["amount"].as_u64().unwrap_or(2) as u8));
        let mut names = Vec::new();
        data.tag("villager_trade", j["trades"].as_str().unwrap_or("").trim_start_matches('#'), &mut names);
        for name in names {
            let t = data.json(&format!("data/minecraft/villager_trade/{name}.json"));
            let stack = |v: &Value| (bare(v["id"].as_str().unwrap_or("")).to_string(), v["count"].as_u64().unwrap_or(1).clamp(1, 64) as u8);
            let (mut wants, mut gives) = (stack(&t["wants"]), stack(&t["gives"]));
            if matches!(gives.0.as_str(), "enchanted_book" | "filled_map" | "tipped_arrow" | "potion") || gives.0.ends_with("_map") || t["given_item_modifier"]["type"] == "minecraft:set_potion" {
                continue;
            }
            if wants.0 == "potion" {
                wants.0 = "water_bottle".into();
            }
            if gives.0 == "suspicious_stew" {
                gives.0 = "mushroom_stew".into();
            }
            let homes = t["merchant_predicate"]["predicate"]["minecraft:predicates"]["minecraft:villager/variant"].as_array().map_or(0, |a| a.iter().filter_map(|v| TYPES.iter().position(|t| Some(*t) == v.as_str().map(bare))).fold(0, |b, i| b | 1 << i));
            let small = |k: &str, usual: u64| t[k].as_u64().unwrap_or(usual).min(255) as u8;
            let also = t["additional_wants"].is_object().then(|| stack(&t["additional_wants"]));
            all.push(Bargain { who, level, homes, wants, also, gives, uses: small("max_uses", 4), worth: small("xp", 1), discount: t["reputation_discount"].as_f64().unwrap_or(0.0) as f32 });
        }
    }
    (all, counts)
}
