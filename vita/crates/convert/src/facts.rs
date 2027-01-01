//! What the game's data says of blocks and items: how hard they are, which tool digs them, what they leave, and what
//! can be made of what. Hardness is read from the code that lists the blocks, the rest from its data files.
use horizon_assets::zip::Zip;
use horizon_vita_core::blocks::Tool;
use horizon_vita_core::loot::{Change, Chart, Count, Entry, Pool, When};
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
    /// The same in the tag's own order, each once.
    pub fn listed(&self, kind: &str, name: &str) -> Vec<String> {
        let (mut out, mut seen) = (Vec::new(), HashSet::new());
        self.tag(kind, name, &mut out);
        out.retain(|n| seen.insert(n.clone()));
        out
    }
    fn tagged(&self, kind: &str, name: &str) -> HashSet<String> {
        self.listed(kind, name).into_iter().collect()
    }
}

fn condition(v: &Value) -> When {
    if v.is_null() {
        return When::Always;
    }
    if let Some(s) = v.as_str() {
        return match bare(s) {
            "tool/can_shear" => When::Shears,
            "tool/can_silk_touch" => When::Silk,
            _ => When::Never,
        };
    }
    if let Some(l) = v.as_array() {
        return When::All(l.iter().map(condition).collect());
    }
    let terms = || v["terms"].as_array().into_iter().flatten().map(condition).collect::<Vec<_>>();
    let float = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
    let word = |v: &Value| match v {
        Value::String(s) => bare(s).to_string(),
        Value::Array(l) => l.iter().filter_map(Value::as_str).map(bare).collect::<Vec<_>>().join("|"),
        v => v.to_string(),
    };
    let is = |k: &str, v: String| When::Is(vec![(k.into(), v)]);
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
        "survives_explosion" => When::Whole,
        "location_check" if !v["predicate"]["biomes"].is_null() => is("biome", word(&v["predicate"]["biomes"])),
        // The other half of a tall plant, which is there.
        "location_check" => When::Always,
        "table_bonus" => When::Fortune(v["chances"].as_array().into_iter().flatten().map(float).collect()),
        "random_chance" => When::Chance(float(&v["chance"])),
        "random_chance_with_enchanted_bonus" => {
            let more = &v["enchanted_chance"];
            When::Looting(float(&v["unenchanted_chance"]), if more.is_object() { float(&more["base"]) } else { float(more) }, float(&more["per_level_above_first"]))
        }
        "killed_by_player" => is("player", "true".into()),
        // Of the tables only that of amethyst clusters asks for a tool by name.
        "match_tool" => match v["predicate"]["items"].as_str() {
            Some("minecraft:shears") => When::Shears,
            Some(tag) if tag.starts_with('#') => When::Tool(TOOLS.with_borrow(|t| t.clone())),
            _ => When::Never,
        },
        "damage_source_properties" => {
            let p = &v["predicate"];
            let mut all = Vec::new();
            if let Some(s) = p["source_entity"]["minecraft:entity_type"].as_str() {
                all.push(("by".to_string(), bare(s).to_string()));
                if let Some(look) = p["source_entity"]["minecraft:components"]["minecraft:frog/variant"].as_str() {
                    all.push(("bylook".into(), bare(look).into()));
                }
            }
            if p["direct_entity"].is_object() {
                all.push(("fireball".into(), "true".into()));
            } else if p.to_string().contains("is_lightning") {
                all.push(("lightning".into(), "true".into()));
            }
            if all.is_empty() { When::Never } else { When::Is(all) }
        }
        "entity_properties" => {
            let who = v["entity"].as_str().unwrap_or("");
            let Some(p) = v["predicate"].as_object() else { return When::Never };
            // Fire aspect on what killed it counts as fire.
            if who == "direct_attacker" {
                return is("burns", "true".into());
            }
            if who == "attacker" {
                return is("by", word(&p["minecraft:entity_type"]));
            }
            let mut all = Vec::new();
            for (k, v) in p {
                match bare(k) {
                    "flags" => {
                        for (flag, key) in [("is_on_fire", "fire"), ("is_baby", "baby")] {
                            if v[flag].is_boolean() {
                                all.push((key.to_string(), word(&v[flag])));
                            }
                        }
                    }
                    "components" => {
                        for (k, v) in v.as_object().into_iter().flatten() {
                            all.push((if k.ends_with("sheep/color") { "color" } else { "look" }.into(), word(v)));
                        }
                    }
                    "type_specific/sheep" => all.push(("sheared".into(), word(&v["sheared"]))),
                    "type_specific/raider" => all.push(("captain".into(), word(&v["is_captain"]))),
                    "type_specific/fishing_hook" => all.push(("open".into(), word(&v["in_open_water"]))),
                    "type_specific/cube_mob" => all.push(("size".into(), if v["size"].is_object() { "more".into() } else { word(&v["size"]) })),
                    "entity_type" => all.push(("kind".into(), word(v))),
                    "vehicle" => all.push(("rides".into(), word(&v["minecraft:entity_type"]))),
                    _ => return When::Never,
                }
            }
            if all.is_empty() { When::Always } else { When::Is(all) }
        }
        _ => When::Never,
    }
}
thread_local! {
    /// `#cluster_max_harvestables`, for `match_tool`.
    static TOOLS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The enchantments' names in the order the pack has them.
    static ENCHANTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// What the tables speak of by name must be known before they are read.
pub fn prepare(data: &Data, enchants: Vec<String>) {
    TOOLS.set(data.listed("item", "cluster_max_harvestables"));
    ENCHANTS.set(enchants);
}
/// The enchantments an `options` names, or all.
fn options(data: &Data, v: &Value) -> Vec<u8> {
    ENCHANTS.with_borrow(|all| {
        let names: Vec<String> = match v {
            Value::String(s) if s.starts_with('#') => data.listed("enchantment", &s[1..]),
            Value::String(s) => vec![bare(s).into()],
            Value::Array(l) => l.iter().filter_map(Value::as_str).map(|s| bare(s).to_string()).collect(),
            _ => all.clone(),
        };
        names.iter().filter_map(|n| all.iter().position(|e| e == n)).map(|i| i as u8).collect()
    })
}
fn change(data: &Data, m: &Value) -> Option<Change> {
    let float = |v: &Value, or: f64| v.as_f64().unwrap_or(or) as f32;
    let place = |folder: &str, name: &Value| -> Option<u8> {
        let at = format!("data/minecraft/{folder}/");
        let mut l: Vec<&str> = data.0.names().filter_map(|n| n.strip_prefix(&at)?.strip_suffix(".json")).collect();
        l.sort_unstable();
        l.iter().position(|n| Some(*n) == name.as_str().map(bare)).map(|i| i as u8)
    };
    Some(match bare(m["type"].as_str().unwrap_or("")) {
        "set_count" => Change::Count(m["add"] == true, count(&m["count"])),
        "apply_bonus" => {
            let p = &m["parameters"];
            match bare(m["formula"].as_str().unwrap_or("")) {
                "ore_drops" => Change::Ores,
                "uniform_bonus_count" => Change::More(p["bonusMultiplier"].as_u64().or(p["bonus_multiplier"].as_u64()).unwrap_or(1) as u8),
                "binomial_with_bonus_count" => Change::Crops(p["extra"].as_u64()? as u8, p["probability"].as_f64()? as f32),
                f => {
                    eprintln!("loot: unknown bonus {f}");
                    return None;
                }
            }
        }
        "enchanted_count_increase" => Change::Looting(count(&m["count"]), m["limit"].as_u64().unwrap_or(0) as u8),
        "limit_count" => Change::Limit(m["limit"]["min"].as_u64().unwrap_or(0) as u8, m["limit"]["max"].as_u64().unwrap_or(64) as u8),
        "explosion_decay" => Change::Decay,
        "furnace_smelt" => Change::Smelt,
        "set_damage" => {
            let d = &m["damage"];
            if d.is_object() { Change::Left(float(&d["min"], 0.0), float(&d["max"], 1.0)) } else { Change::Left(float(d, 1.0), float(d, 1.0)) }
        }
        "enchant_randomly" => Change::Enchant(options(data, &m["options"])),
        "enchant_with_levels" => Change::Levels(count(&m["levels"]), options(data, &m["options"])),
        "set_enchantments" => Change::Set(m["enchantments"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((*options(data, &Value::String(k.clone())).first()?, v.as_f64().or(v["value"].as_f64()).unwrap_or(1.0) as u8))).collect()),
        "set_potion" => Change::Potion(bare(m["id"].as_str()?).into()),
        "set_stew_effect" => Change::Stew(m["effects"].as_array()?.iter().filter_map(|e| {
            let d = &e["duration"];
            let (a, b) = if d.is_object() { (float(&d["min"], 1.0), float(&d["max"], 1.0)) } else { (float(d, 1.0), float(d, 1.0)) };
            Some((horizon_vita_core::wares::effect(bare(e["type"].as_str()?))?, a, b))
        }).collect()),
        "set_ominous_bottle_amplifier" => {
            let d = &m["amplifier"];
            if d.is_object() { Change::Ominous(float(&d["min"], 0.0), float(&d["max"], 0.0)) } else { Change::Ominous(float(d, 0.0), float(d, 0.0)) }
        }
        "set_instrument" => {
            let all = data.listed("instrument", m["options"].as_str()?.trim_start_matches('#'));
            Change::Horn(all.iter().filter_map(|n| place("instrument", &Value::String(n.clone()))).collect())
        }
        "exploration_map" => {
            let to = m["destination"].as_str().unwrap_or("#on_treasure_maps");
            let small = |k: &str, or: u64| m[k].as_u64().unwrap_or(or).min(255) as u8;
            Change::Chart(Chart {
                to: if let Some(tag) = to.strip_prefix('#') { data.listed("worldgen/structure", tag) } else { vec![bare(to).into()] },
                kind: bare(m["decoration"].as_str().unwrap_or("mansion")).into(),
                zoom: small("zoom", 2),
                fresh: m["skip_existing_chunks"] != false,
                radius: small("search_radius", 50),
            })
        }
        "set_random_dyes" => Change::Dyes(count(&m["number_of_dyes"]["inputs"][1])),
        "set_random_potion" => {
            let all = data.listed("potion", m["options"].as_str()?.trim_start_matches('#'));
            Change::Potions(all.iter().map(|n| horizon_vita_core::wares::potion(n)).filter(|p| *p > 0).collect())
        }
        "set_components" => {
            let t = &m["components"]["minecraft:trim"];
            Change::Trim(place("trim_material", &t["material"])?, place("trim_pattern", &t["pattern"])?)
        }
        // What a block keeps of itself is the simulation's: `Sim::spoils`. A map's name goes by its mark.
        "copy_components" | "copy_state" | "filtered" | "set_name" => return None,
        f => {
            eprintln!("loot: unknown change {f}");
            return None;
        }
    })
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
            let list = listed(&v["modifier"]).into_iter().chain(after.iter().cloned());
            let changes = list.filter_map(|m| Some((condition(&m["condition"]), change(data, &m)?))).filter(|c| c.0 != When::Never).collect();
            Some(Entry::Item { name: bare(v["name"].as_str()?).into(), when, changes })
        }
        "empty" => Some(Entry::Nothing),
        "alternatives" => Some(Entry::First(when, v["children"].as_array()?.iter().filter_map(|c| entry(data, c, after)).collect())),
        // What is in a box or a pot is the simulation's, too.
        "dynamic" => None,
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
        entries: p["entries"].as_array().into_iter().flatten().filter_map(|e| Some((e["weight"].as_u64().unwrap_or(1).min(9999) as u16, e["quality"].as_i64().unwrap_or(0) as i8, entry(data, e, &after)?))).collect(),
    });
    all.filter(|p| p.when != When::Never && !p.entries.is_empty()).collect()
}
/// All tables that belong to no block and no mob, by their names: chests, fishing, gifts, shearing and the rest.
pub fn chests(data: &Data) -> Vec<(String, Vec<Pool>)> {
    let names = data.0.names().filter_map(|n| n.strip_prefix("data/minecraft/loot_table/")?.strip_suffix(".json")).filter(|n| !n.starts_with("blocks/") && (!n.starts_with("entities/") || n.matches('/').count() > 1));
    names.map(|n| (n.to_string(), pools(data, &data.json(&format!("data/minecraft/loot_table/{n}.json"))))).filter(|t| !t.1.is_empty()).collect()
}
pub fn spoils(data: &Data, mob: &str) -> Vec<Pool> {
    pools(data, &data.json(&format!("data/minecraft/loot_table/entities/{mob}.json")))
}

/// `blocks`: all of them, each with its hardness, how well it stands a blast and whether it needs the right tool.
pub fn facts(data: &Data, blocks: &[(String, [f32; 2], bool)]) -> Vec<Fact> {
    let tools: Vec<(Tool, HashSet<String>)> = [(Tool::Pickaxe, "pickaxe"), (Tool::Axe, "axe"), (Tool::Shovel, "shovel"), (Tool::Hoe, "hoe")].map(|(t, n)| (t, data.tagged("block", &format!("mineable/{n}")))).into();
    let tiers: Vec<HashSet<String>> = ["stone", "iron", "diamond"].map(|t| data.tagged("block", &format!("needs_{t}_tool"))).into();
    blocks
        .iter()
        .map(|(name, hardness, needs_tool)| {
            // What hangs on a wall leaves what stands on the floor does.
            let own = |n: &str| format!("data/minecraft/loot_table/blocks/{n}.json");
            let table = if data.0.names().any(|n| n == own(name)) { own(name) } else { own(&name.replace("wall_", "")) };
            Fact {
                name: name.clone(),
                hardness: hardness[0],
                resists: hardness[1],
                needs_tool: *needs_tool,
                tool: tools.iter().find(|t| t.1.contains(name)).map_or(0, |t| t.0 as u8),
                tier: tiers.iter().rposition(|t| t.contains(name)).map_or(0, |i| i as u8 + 1),
                loot: pools(data, &data.json(&table)),
            }
        })
        .collect()
}

/// The game's written data ("stringified" NBT) as a value.
fn snbt(s: &str) -> Option<Value> {
    fn word<'a>(s: &mut &'a str) -> Option<&'a str> {
        *s = s.trim_start();
        let quote = s.chars().next()?;
        if matches!(quote, '"' | '\'') {
            let end = s[1..].find(quote)? + 1;
            let w = &s[1..end];
            *s = &s[end + 1..];
            return Some(w);
        }
        let end = s.find(|c: char| matches!(c, ',' | ':' | '}' | ']')).unwrap_or(s.len());
        let w = s[..end].trim();
        *s = &s[end..];
        Some(w)
    }
    fn next(s: &mut &str, c: char) -> bool {
        *s = s.trim_start();
        s.starts_with(c) && {
            *s = &s[1..];
            true
        }
    }
    fn value(s: &mut &str) -> Option<Value> {
        if next(s, '{') {
            let mut map = serde_json::Map::new();
            while !next(s, '}') {
                let k = word(s)?.to_string();
                next(s, ':').then_some(())?;
                map.insert(k, value(s)?);
                next(s, ',');
            }
            return Some(Value::Object(map));
        }
        if next(s, '[') {
            let mut list = Vec::new();
            while !next(s, ']') {
                list.push(value(s)?);
                next(s, ',');
            }
            return Some(Value::Array(list));
        }
        let text = s.trim_start().starts_with(['"', '\'']);
        let w = word(s)?;
        Some(match w.trim_end_matches(['b', 's', 'L', 'f', 'd']).parse::<f64>() {
            Ok(n) if !text => n.into(),
            _ => w.into(),
        })
    }
    value(&mut &*s)
}
/// An item with what is written on it after a bar, as `extra::parse` reads it.
fn worded(v: &Value) -> String {
    let name = bare(v["id"].as_str().unwrap_or(""));
    let c = |k: &str| &v["components"][format!("minecraft:{k}")];
    let mut more = Vec::new();
    let text = |v: &Value| v.as_str().map(|s| bare(s).to_string());
    more.extend(text(&c("potion_contents")["potion"]).map(|p| format!("p={p}")));
    more.extend(c("stored_enchantments").as_object().map(|o| format!("e={}", o.iter().map(|(k, l)| format!("{}:{}", bare(k), l.as_f64().unwrap_or(1.0))).collect::<Vec<_>>().join(","))));
    more.extend(c("suspicious_stew_effects").as_array().map(|l| format!("f={}", l.iter().map(|e| format!("{}:{}:0", bare(e["id"].as_str().unwrap_or("")), e["duration"].as_f64().unwrap_or(160.0))).collect::<Vec<_>>().join(","))));
    more.extend(text(c("painting/variant")).map(|p| format!("q={p}")));
    more.extend(text(c("instrument")).map(|p| format!("h={p}")));
    more.extend(c("ominous_bottle_amplifier").as_f64().map(|n| format!("k={}:0", n + 1.0)));
    more.extend(c("fireworks")["flight_duration"].as_f64().map(|n| format!("l={n}")));
    more.extend(c("banner_patterns").as_array().map(|l| {
        let color = |v: &Value| horizon_vita_core::looks::COLORS.iter().position(|c| v == c).unwrap_or(0);
        format!("n=Ominous%20Banner;y={}", l.iter().map(|p| format!("{}:{}", bare(p["pattern"].as_str().unwrap_or("")), color(&p["color"]))).collect::<Vec<_>>().join(","))
    }));
    if more.is_empty() { name.into() } else { format!("{name}|{}", more.join(";")) }
}
/// The tabs of the creative inventory with all that is in them, as `pack::Pack::tabs` has them. What only those who
/// write commands use is left out.
pub fn tabs(all: &Value) -> Vec<(String, String, Vec<String>)> {
    let name = |v: &Value| bare(v["id"].as_str().unwrap_or("")).to_string();
    let item = |s: &Value| Some(worded(&snbt(s.as_str()?)?));
    let shown = all["tabs"].as_array().into_iter().flatten().filter(|t| matches!(t["type"].as_str(), Some("CATEGORY" | "SEARCH")) && t["id"] != "minecraft:op_blocks");
    shown.map(|t| (t["title"].as_str().unwrap_or("").to_string(), t["icon"].as_str().and_then(snbt).map_or(String::new(), |v| name(&v)), t["items"].as_array().into_iter().flatten().filter_map(item).collect())).collect()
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
        // A stew says what it does.
        let makes = if result["components"].is_object() { worded(result) } else { makes };
        let page = ["equipment", "building", "misc", "redstone"].iter().position(|c| v["category"] == **c).unwrap_or(2) as u8;
        let group = v["group"].as_str().unwrap_or("").to_string();
        let cooks = |kind, ticks| (kind, v["cookingtime"].as_u64().unwrap_or(ticks) as u16);
        let kind = match bare(v["type"].as_str().unwrap_or("")) {
            "crafting_shaped" => {
                let rows: Vec<&str> = v["pattern"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).collect();
                let wide = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
                let cells: Option<Vec<u16>> = rows.iter().flat_map(|r| r.chars().chain(std::iter::repeat(' ')).take(wide)).map(|c| if c == ' ' { Some(NONE) } else { set(&v["key"][c.to_string()]) }).collect();
                if let Some(cells) = cells.filter(|c| !c.is_empty()) {
                    out.recipes.push(Written { wide: wide as u8, high: rows.len() as u8, cells, makes, count, page, group });
                }
                continue;
            }
            "crafting_shapeless" => {
                let cells: Option<Vec<u16>> = v["ingredients"].as_array().into_iter().flatten().map(&mut set).collect();
                if let Some(cells) = cells.filter(|c| !c.is_empty()) {
                    out.recipes.push(Written { wide: 0, high: 0, cells, makes, count, page, group });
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
    let at = |n: &str| place[n.split('|').next().unwrap_or(n)];
    out.recipes.sort_by_key(|r| at(&r.makes));
    out.cooking.sort_by_key(|r| at(&r.makes));
    let mut list: Vec<(Vec<String>, u16)> = sets.into_iter().collect();
    list.sort_by_key(|s| s.1);
    out.sets = list.into_iter().map(|s| s.0).collect();
    out
}

/// `trade_set`, `villager_trade`: what villagers and the wandering trader offer.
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
            let (wants, gives) = (stack(&t["wants"]), stack(&t["gives"]));
            let changes: Vec<_> = listed(&t["given_item_modifier"]).iter().filter_map(|m| Some((condition(&m["condition"]), change(data, m)?))).collect();
            let homes = t["merchant_predicate"]["predicate"]["minecraft:predicates"]["minecraft:villager/variant"].as_array().map_or(0, |a| a.iter().filter_map(|v| TYPES.iter().position(|t| Some(*t) == v.as_str().map(bare))).fold(0, |b, i| b | 1 << i));
            let small = |k: &str, usual: u64| t[k].as_u64().unwrap_or(usual).min(255) as u8;
            let also = t["additional_wants"].is_object().then(|| stack(&t["additional_wants"]));
            all.push(Bargain { who, level, homes, wants, also, gives, uses: small("max_uses", 4), worth: small("xp", 1), discount: t["reputation_discount"].as_f64().unwrap_or(0.0) as f32, changes });
        }
    }
    (all, counts)
}
