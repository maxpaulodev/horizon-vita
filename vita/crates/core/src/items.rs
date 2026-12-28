//! Items: every block of the world file, and everything that is no block. Of the latter the player's own game gives the
//! names and pictures; what they do is told by their names here.
use crate::blocks::{Blocks, Info, Tool};
use crate::extra::{Extra, More};
use crate::mobs::Species;
use crate::wares::{self, Ware};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Items from here on are no blocks.
pub const THINGS: u16 = 0xa000;

/// What there is without the game's own list; the pictures of these are drawn by `art`.
pub const OWN: [&str; 11] = ["iron_sword", "iron_pickaxe", "iron_axe", "iron_shovel", "shears", "wheat", "carrot", "wheat_seeds", "cooked_beef", "apple", "water_bucket"];

/// `ComposterBlock.bootStrap`: how often a thing adds a layer to a composter; 0 for one that never does.
pub fn compost(name: &str) -> f32 {
    let ends = |l: &[&str]| l.iter().any(|e| name.ends_with(e));
    match name {
        "cake" | "pumpkin_pie" => 1.0,
        "baked_potato" | "bread" | "brown_mushroom_block" | "cookie" | "flowering_azalea" | "hay_block" | "nether_wart_block" | "pitcher_plant" | "red_mushroom_block" | "straw_bed" | "torchflower" | "warped_wart_block" => 0.85,
        "allium" | "apple" | "azalea" | "azure_bluet" | "beetroot" | "big_dripleaf" | "blue_orchid" | "brown_mushroom" | "carrot" | "carved_pumpkin" | "closed_eyeblossom" | "cocoa_beans" | "cornflower" | "crimson_fungus" | "crimson_roots" | "dandelion" | "fern" | "large_fern" | "lilac" | "lily_of_the_valley" | "lily_pad" | "melon" | "moss_block" | "mushroom_stem" | "nether_wart" | "open_eyeblossom" | "oxeye_daisy" | "pale_moss_block" | "peony" | "poppy" | "potato" | "pumpkin" | "red_mushroom" | "rose_bush" | "sea_pickle" | "shelf_mushroom" | "shroomlight" | "spore_blossom" | "sunflower" | "warped_fungus" | "warped_roots" | "wheat" | "wither_rose" => 0.65,
        _ if name.ends_with("_tulip") => 0.65,
        "cactus" | "dried_kelp_block" | "flowering_azalea_leaves" | "glow_lichen" | "melon_slice" | "nether_sprouts" | "sugar_cane" | "tall_grass" | "twisting_vines" | "vine" | "weeping_vines" => 0.5,
        "beetroot_seeds" | "bush" | "cactus_flower" | "dried_kelp" | "firefly_bush" | "glow_berries" | "hanging_roots" | "kelp" | "leaf_litter" | "mangrove_propagule" | "mangrove_roots" | "melon_seeds" | "moss_carpet" | "pale_hanging_moss" | "pale_moss_carpet" | "pink_petals" | "pitcher_pod" | "pumpkin_seeds" | "red_shrub" | "seagrass" | "short_dry_grass" | "short_grass" | "small_dripleaf" | "sweet_berries" | "tall_dry_grass" | "torchflower_seeds" | "wheat_seeds" | "wildflowers" => 0.3,
        _ if ends(&["_leaves", "_sapling"]) => 0.3,
        _ => 0.0,
    }
}
/// Where a piece of armour goes: head, chest, legs, feet.
pub const ARMOR: usize = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub name: String,
    pub most: u8,
    /// Uses until it breaks; 0 never does.
    pub lasts: u16,
    pub tool: Tool,
    /// 0 wood and gold, 1 stone and copper, 2 iron, 3 diamond, 4 netherite.
    pub tier: u8,
    /// How fast it digs what it is made for.
    pub speed: f32,
    pub damage: f32,
    /// Ticks between two full blows.
    pub pause: f32,
    /// Hunger and saturation it gives.
    pub food: Option<(u8, f32)>,
    /// Place, points and toughness.
    pub armor: Option<(usize, u8, f32)>,
    /// The points of what animals wear.
    pub guards: Option<f32>,
    /// How much of a blow's push it takes away.
    pub firm: f32,
    /// What it sounds like when put on.
    pub dress: String,
    /// How well it takes enchantments, which it can have, and which a table gives it.
    pub enchantable: u8,
    pub takes: Vec<u8>,
    pub usual: Vec<u8>,
    /// Common, uncommon, rare, epic.
    pub rarity: u8,
    /// Can be eaten by those who are full.
    pub always: bool,
    /// Ticks it takes to eat or drink it; 0 for what is neither.
    pub eats: i32,
    pub drinks: bool,
    /// What eating it brings: how often, and which effects, for so long and so strong.
    pub brings: Vec<(f32, Vec<(u8, i32, u8)>)>,
    /// The effect it ends, or `all`.
    pub cures: String,
    /// It throws whoever eats it about.
    pub jumps: bool,
    /// What is left of it once used.
    pub leaves: String,
    /// Ticks until the next can be used.
    pub wait: i32,
    pub fuel: i32,
    /// What an anvil mends it with.
    pub mends: Vec<String>,
    /// The wear of a blow with it.
    pub hits: u16,
    /// The music on it, how many ticks that lasts, and what a comparator makes of it.
    pub disc: Option<(String, i32, u8)>,
    /// The trim it is a material for, 1 and its place.
    pub trims: u8,
    /// The patterns a loom gets by it.
    pub layers: Vec<u8>,
    pub fireproof: bool,
}

/// Hunger and the saturation that comes with it, as `Foods` has them.
const FOODS: [(&str, u8, f32); 41] = [
    ("apple", 4, 2.4), ("baked_potato", 5, 6.0), ("beef", 3, 1.8), ("beetroot", 1, 1.2), ("beetroot_soup", 6, 7.2),
    ("bread", 5, 6.0), ("carrot", 3, 3.6), ("chicken", 2, 1.2), ("chorus_fruit", 4, 2.4), ("cod", 2, 0.4),
    ("cooked_beef", 8, 12.8), ("cooked_chicken", 6, 7.2), ("cooked_cod", 5, 6.0), ("cooked_mutton", 6, 9.6), ("cooked_porkchop", 8, 12.8),
    ("cooked_rabbit", 5, 6.0), ("cooked_salmon", 6, 9.6), ("cookie", 2, 0.4), ("dried_kelp", 1, 0.6), ("enchanted_golden_apple", 4, 9.6),
    ("golden_apple", 4, 9.6), ("golden_carrot", 6, 14.4), ("honey_bottle", 6, 1.2), ("melon_slice", 2, 1.2), ("mushroom_stew", 6, 7.2),
    ("mutton", 2, 1.2), ("poisonous_potato", 2, 1.2), ("porkchop", 3, 1.8), ("potato", 1, 0.6), ("pufferfish", 1, 0.2),
    ("pumpkin_pie", 8, 4.8), ("rabbit", 3, 1.8), ("rabbit_stew", 10, 12.0), ("rotten_flesh", 4, 0.8), ("salmon", 2, 0.4),
    ("spider_eye", 2, 3.2), ("suspicious_stew", 6, 7.2), ("sweet_berries", 2, 0.4), ("glow_berries", 2, 0.4), ("tropical_fish", 1, 0.2),
    ("cake_slice", 2, 0.4),
];
/// Each material: its name on tools, tier, uses, speed, and the damage of its sword, axe, pickaxe and shovel.
type Tier = (&'static str, u8, u16, f32, [f32; 4]);
const TIERS: [Tier; 7] = [
    ("wooden", 0, 59, 2.0, [4.0, 7.0, 2.0, 2.5]),
    ("golden", 0, 32, 12.0, [4.0, 7.0, 2.0, 2.5]),
    ("stone", 1, 131, 4.0, [5.0, 9.0, 3.0, 3.5]),
    ("copper", 1, 190, 5.0, [5.0, 9.0, 3.0, 3.5]),
    ("iron", 2, 250, 6.0, [6.0, 9.0, 4.0, 4.5]),
    ("diamond", 3, 1561, 8.0, [7.0, 9.0, 5.0, 5.5]),
    ("netherite", 4, 2031, 9.0, [8.0, 10.0, 6.0, 6.5]),
];
/// Each armour: points from head to feet, how long it lasts, toughness.
type Plate = (&'static str, [u8; 4], u16, f32);
const PLATES: [Plate; 8] = [
    ("leather", [1, 3, 2, 1], 5, 0.0),
    ("copper", [2, 4, 3, 1], 11, 0.0),
    ("chainmail", [2, 5, 4, 1], 15, 0.0),
    ("iron", [2, 6, 5, 2], 15, 0.0),
    ("golden", [2, 5, 3, 1], 7, 0.0),
    ("diamond", [3, 8, 6, 3], 33, 2.0),
    ("turtle", [2, 0, 0, 0], 25, 0.0),
    ("netherite", [3, 8, 6, 3], 37, 3.0),
];

/// Putting on armor (`ArmorMaterials`).
fn dress(item: &str) -> &'static str {
    match item.split('_').next().unwrap_or("") {
        "leather" => "item.armor.equip_leather",
        "chainmail" => "item.armor.equip_chain",
        "iron" => "item.armor.equip_iron",
        "golden" => "item.armor.equip_gold",
        "diamond" => "item.armor.equip_diamond",
        "netherite" => "item.armor.equip_netherite",
        "turtle" => "item.armor.equip_turtle",
        "copper" => "item.armor.equip_copper",
        _ => "item.armor.equip_generic",
    }
}
impl Item {
    fn new(name: &str) -> Self {
        let mut i = Item { name: name.into(), most: 64, speed: 1.0, damage: 1.0, pause: 5.0, ..Default::default() };
        i.food = FOODS.iter().find(|f| f.0 == name).map(|f| (f.1, f.2));
        let (made, kind) = name.split_once('_').unwrap_or(("", name));
        if let Some(t) = TIERS.iter().find(|t| t.0 == made) {
            // The ticks between blows: 20 over the attack speed.
            let axe = [1.25, 1.0, 1.25, 1.25, 1.1, 1.0, 1.0][TIERS.iter().position(|o| o.0 == made).unwrap_or(0)];
            let (tool, damage, pause) = match kind {
                "sword" => (Tool::Sword, t.4[0], 12.5),
                "axe" => (Tool::Axe, t.4[1], 20.0 * axe),
                "pickaxe" => (Tool::Pickaxe, t.4[2], 16.7),
                "shovel" => (Tool::Shovel, t.4[3], 20.0),
                "hoe" => (Tool::Hoe, 1.0, 20.0 / (1.0 + t.1.min(3) as f32)),
                _ => (Tool::None, 1.0, 5.0),
            };
            if tool != Tool::None {
                (i.most, i.tool, i.tier, i.lasts, i.speed, i.damage, i.pause) = (1, tool, t.1, t.2, t.3, damage, pause);
            }
        }
        if let (Some(p), Some(at)) = (PLATES.iter().find(|p| p.0 == made), ["helmet", "chestplate", "leggings", "boots"].iter().position(|k| *k == kind)) {
            i.armor = Some((at, p.1[at], p.3));
            (i.most, i.lasts) = (1, p.2 * [11, 16, 15, 13][at]);
        }
        match name {
            "shears" => (i.most, i.tool, i.lasts, i.speed) = (1, Tool::Shears, 238, 2.0),
            "flint_and_steel" => (i.most, i.lasts) = (1, 64),
            "bow" => (i.most, i.lasts) = (1, 384),
            "fishing_rod" => (i.most, i.lasts) = (1, 64),
            "crossbow" => (i.most, i.lasts) = (1, 465),
            "trident" => (i.most, i.lasts, i.damage) = (1, 250, 9.0),
            "elytra" => (i.most, i.lasts) = (1, 432),
            "ender_pearl" | "snowball" | "egg" | "honey_bottle" | "bucket" | "written_book" => i.most = 16,
            _ => {}
        }
        let single = ["_bucket", "_boat", "_raft", "minecart", "potion", "_stew", "_soup", "_horse_armor", "music_disc_", "_bundle", "_harness", "_spear", "_on_a_stick"];
        if single.iter().any(|s| name.contains(s)) || matches!(name, "bundle" | "saddle" | "enchanted_book" | "writable_book" | "spyglass" | "shield" | "mace" | "brush" | "totem_of_undying") {
            i.most = 1;
        }
        if i.food.is_some() {
            i.eats = 32;
        }
        i.fuel = fuel_by_name(name);
        i.dress = dress(name).into();
        i.hits = matches!(i.tool, Tool::Pickaxe | Tool::Axe | Tool::Shovel | Tool::Hoe) as u16 * 2 + (i.tool == Tool::Sword) as u16;
        i
    }
    /// The same by what the game itself says of it.
    fn known(name: &str, w: &Ware) -> Self {
        let mut i = Item::new(name);
        i.most = w.number("m").unwrap_or(64);
        i.lasts = w.number("d").unwrap_or(0);
        i.rarity = w.number("r").unwrap_or(0);
        let part = |k: &str, at: usize| w.get(k).and_then(|v| v.split(',').nth(at)).unwrap_or("");
        let number = |k: &str, at: usize| part(k, at).parse::<f32>().unwrap_or(0.0);
        i.food = w.get("f").map(|_| (number("f", 0) as u8, number("f", 1)));
        i.always = number("f", 2) > 0.0;
        (i.eats, i.drinks) = (number("c", 0) as i32, part("c", 1) == "drink");
        i.brings = w.get("fx").into_iter().filter_map(|v| v.split_once('/')).map(|(chance, all)| {
            let one = |e: &str| {
                let mut p = e.split(':');
                Some((wares::effect(p.next()?)?, p.next()?.parse().ok()?, p.next()?.parse().ok()?))
            };
            (chance.parse().unwrap_or(1.0), all.split(',').filter_map(one).collect())
        }).collect();
        i.cures = part("cure", 0).into();
        i.jumps = w.get("jump").is_some();
        i.leaves = part("b", 0).into();
        i.wait = w.number("w").unwrap_or(0);
        i.damage = w.number("a").unwrap_or(1.0);
        i.pause = w.number("s").unwrap_or(5.0);
        i.armor = ["head", "chest", "legs", "feet"].iter().position(|s| *s == part("q", 0)).map(|at| (at, number("q", 1) as u8, number("q", 2)));
        i.guards = (part("q", 0) == "body").then(|| number("q", 1));
        (i.firm, i.dress) = (number("q", 3), part("q", 4).into());
        i.hits = w.number("h").unwrap_or(0);
        i.enchantable = w.number("e").unwrap_or(0);
        (i.takes, i.usual) = (w.places("n"), w.places("o"));
        i.fuel = w.number("u").unwrap_or(0);
        i.mends = w.list("x").iter().map(|n| n.to_string()).collect();
        i.disc = w.get("j").map(|_| (part("j", 0).into(), number("j", 1) as i32, number("j", 2) as u8));
        i.trims = w.get("t").and_then(|t| wares::lists().materials.iter().position(|m| m == t)).map_or(0, |i| i as u8 + 1);
        i.layers = w.list("y").iter().filter_map(|n| wares::lists().patterns.iter().position(|p| p == n)).map(|i| i as u8).collect();
        i.fireproof = w.get("z").is_some();
        i
    }
}

struct Table {
    list: Vec<Item>,
    names: HashMap<String, u16>,
    /// Those that are blocks, where the game tells of them.
    others: HashMap<String, Item>,
}
fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let names: Vec<String> = match crate::pack::pack() {
            Some(p) => p.items.iter().map(|i| i.0.clone()).collect(),
            None => OWN.iter().map(|n| n.to_string()).chain(Species::ALL.iter().filter(|s| s.own()).map(|s| format!("{}_spawn_egg", s.name()))).collect(),
        };
        let known = &wares::book().items;
        let list: Vec<Item> = names.iter().map(|n| known.get(n).map_or_else(|| Item::new(n), |w| Item::known(n, w))).collect();
        let names: HashMap<String, u16> = names.into_iter().enumerate().map(|(i, n)| (n, i as u16)).collect();
        let others = known.iter().filter(|k| !names.contains_key(k.0)).map(|(n, w)| (n.clone(), Item::known(n, w))).collect();
        Table { list, names, others }
    })
}
/// By the state's number, which item a block is. It is asked for often, so it is laid out once.
static BLOCKS: OnceLock<Vec<Option<&'static Item>>> = OnceLock::new();
/// Has the items of these blocks looked up; without the game's own list there is nothing to know.
pub(crate) fn acquaint(info: &[Info]) {
    if !wares::book().items.is_empty() {
        BLOCKS.get_or_init(|| info.iter().map(|i| table().others.get(&*i.block)).collect());
    }
}
/// All that is known of an item.
pub fn item(item: u16) -> Option<&'static Item> {
    match Thing::of(item) {
        Some(t) => Some(t.item()),
        None => BLOCKS.get()?.get(item as usize).copied().flatten(),
    }
}
pub fn named(name: &str) -> Option<&'static Item> {
    Thing::named(name).map(Thing::item).or_else(|| table().others.get(name))
}

/// An item that is no block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thing(u16);
impl Thing {
    pub fn all() -> impl Iterator<Item = Thing> {
        (0..table().list.len() as u16).map(Thing)
    }
    pub fn index(self) -> usize {
        self.0 as usize
    }
    pub fn id(self) -> u16 {
        THINGS + self.0
    }
    pub fn of(item: u16) -> Option<Thing> {
        item.checked_sub(THINGS).filter(|&i| (i as usize) < table().list.len()).map(Thing)
    }
    pub fn named(name: &str) -> Option<Thing> {
        table().names.get(name).copied().map(Thing)
    }
    pub fn item(self) -> &'static Item {
        &table().list[self.0 as usize]
    }
    pub fn name(self) -> &'static str {
        &self.item().name
    }
    /// The mob an egg holds.
    pub fn egg(self) -> Option<Species> {
        let s = self.name().strip_suffix("_spawn_egg")?;
        Species::by_name(s)
    }
}
/// How many of an item go on one place.
pub fn most(id: u16) -> u8 {
    item(id).map_or(64, |i| i.most)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct Stack {
    /// A block's state, or [`THINGS`] and up. A count of 0 is an empty slot.
    pub item: u16,
    pub count: u8,
    /// Uses it has had.
    pub worn: u16,
    /// Whatever else it is.
    pub more: More,
}
impl Stack {
    pub fn new(item: u16, count: u8) -> Self {
        Self { item, count, ..Default::default() }
    }
    /// The same with something about it changed.
    pub fn with(mut self, change: impl FnOnce(&mut Extra)) -> Self {
        let mut e = (*self.more.get()).clone();
        change(&mut e);
        self.more = More::of(e);
        self
    }
    pub fn info(&self) -> Option<&'static Item> {
        if self.empty() { None } else { item(self.item) }
    }
    pub fn empty(&self) -> bool {
        self.count == 0
    }
    pub fn thing(&self) -> Option<Thing> {
        if self.empty() { None } else { Thing::of(self.item) }
    }
    pub fn name(&self) -> &'static str {
        self.thing().map_or("", Thing::name)
    }
    /// Whether both can lie on one place.
    pub fn like(&self, o: &Stack) -> bool {
        !self.empty() && !o.empty() && self.item == o.item && self.worn == o.worn && self.more == o.more
    }
    /// Takes up to `n` off.
    pub fn take(&mut self, n: u8) -> Stack {
        let n = n.min(self.count);
        self.count -= n;
        let out = Stack { count: n, ..*self };
        if self.count == 0 {
            *self = Stack::default();
        }
        out
    }
    /// What it is called in the game's files, block or not.
    pub fn name_of(&self, blocks: &Blocks) -> String {
        if self.empty() { String::new() } else { name(blocks, self.item) }
    }
    /// Puts as much of `o` here as fits.
    pub fn put(&mut self, o: &mut Stack) {
        self.put_some(o, u8::MAX);
    }
    /// The same where no more than `room` may lie.
    pub fn put_some(&mut self, o: &mut Stack, room: u8) {
        if o.empty() || !(self.empty() || self.like(o)) {
            return;
        }
        let n = o.count.min(most(o.item).min(room).saturating_sub(self.count));
        if n == 0 {
            return;
        }
        *self = Stack { count: self.count + n, ..*o };
        o.take(n);
    }
}

/// The name an item is saved and shown by.
pub fn name(blocks: &Blocks, item: u16) -> String {
    match Thing::of(item) {
        Some(t) => t.name().into(),
        None => blocks.info.get(item as usize).map_or(String::new(), |i| i.block.to_string()),
    }
}
/// The item called that. Those of version 0.3 and before had names of this project's own.
pub fn by_name(blocks: &Blocks, name: &str) -> Option<u16> {
    let now = match name {
        "sword" | "pickaxe" | "axe" | "shovel" => &format!("iron_{name}"),
        "seeds" => "wheat_seeds",
        "meat" => "cooked_beef",
        "puffer_egg" => if Thing::named("creeper_spawn_egg").is_some() { "creeper_spawn_egg" } else { "puffer_spawn_egg" },
        n if n.ends_with("_egg") && !n.ends_with("spawn_egg") && Thing::named(n).is_none() => &format!("{}_spawn_egg", &n[..n.len() - 4]),
        n => n,
    };
    Thing::named(now).map(Thing::id).or_else(|| blocks.item(now))
}

/// Ticks a thing burns in a furnace.
pub fn fuel(name: &str) -> i32 {
    match wares::book().items.get(name) {
        Some(w) => w.number("u").unwrap_or(0),
        None => named(name).map_or_else(|| fuel_by_name(name), |i| i.fuel),
    }
}
fn fuel_by_name(name: &str) -> i32 {
    let wood = ["oak", "spruce", "birch", "jungle", "acacia", "cherry", "mangrove", "bamboo", "poplar"].iter().any(|w| name.contains(w));
    match name {
        "lava_bucket" => 20000,
        "coal_block" => 16000,
        "dried_kelp_block" => 4001,
        "blaze_rod" => 2400,
        "coal" | "charcoal" => 1600,
        "bow" | "fishing_rod" | "ladder" | "crafting_table" | "cartography_table" | "fletching_table" | "smithing_table" | "loom" | "bookshelf" | "chiseled_bookshelf" | "lectern" | "composter" | "chest" | "trapped_chest" | "barrel" | "daylight_detector" | "jukebox" | "note_block" => 300,
        "stick" | "bowl" | "dead_bush" | "azalea" | "flowering_azalea" => 100,
        "bamboo" | "scaffolding" => 50,
        _ if name.starts_with("wooden_") => 200,
        _ if name.ends_with("_wool") || name.ends_with("_sapling") => 100,
        _ if name.ends_with("_carpet") => 67,
        _ if !wood || name.contains("leaves") => 0,
        _ if name.ends_with("_slab") => 150,
        _ if name.ends_with("_door") || name.ends_with("_sign") => 200,
        _ if name.ends_with("_button") => 100,
        _ if name.ends_with("_boat") || name.ends_with("_raft") => 1200,
        _ if ["_planks", "_log", "_wood", "_stairs", "_fence", "_fence_gate", "_trapdoor", "_pressure_plate", "_block", "_mosaic", "_shelf"].iter().any(|e| name.ends_with(e)) => 300,
        _ => 0,
    }
}

pub const BAR: usize = 9;
/// The bar and three rows of nine.
pub const SLOTS: usize = 36;

#[derive(Clone, Debug, PartialEq)]
pub struct Inventory {
    pub slots: [Stack; SLOTS],
    pub armor: [Stack; ARMOR],
    /// What the other hand holds.
    pub off: Stack,
    pub held: usize,
    /// It is the other hand that acts now.
    pub other: bool,
}
impl Default for Inventory {
    fn default() -> Self {
        Self { slots: [Stack::default(); SLOTS], armor: [Stack::default(); ARMOR], off: Stack::default(), held: 0, other: false }
    }
}
impl Inventory {
    /// What the acting hand holds.
    pub fn hand(&self) -> Stack {
        if self.other { self.off } else { self.slots[self.held] }
    }
    pub fn hand_mut(&mut self) -> &mut Stack {
        if self.other { &mut self.off } else { &mut self.slots[self.held] }
    }
    /// Puts a stack in, onto its like first; returns what did not fit.
    pub fn give(&mut self, mut s: Stack) -> Stack {
        for like in [true, false] {
            for to in &mut self.slots {
                if if like { to.like(&s) } else { to.empty() } {
                    to.put(&mut s);
                }
                if s.empty() {
                    return s;
                }
            }
        }
        s
    }
    pub fn add(&mut self, item: u16, count: u8) -> u8 {
        self.give(Stack::new(item, count)).count
    }
    pub fn count(&self, item: u16) -> usize {
        self.slots.iter().filter(|s| !s.empty() && s.item == item).map(|s| s.count as usize).sum()
    }
    /// Takes one of an item from wherever it is.
    pub fn remove(&mut self, item: u16) -> bool {
        self.slots.iter_mut().rev().find(|s| !s.empty() && s.item == item).map(|s| s.take(1)).is_some()
    }
    /// Uses up one of what is held.
    pub fn spend(&mut self) {
        self.hand_mut().take(1);
    }
    /// Wears what is held; true when that broke it.
    pub fn wear(&mut self, by: u16) -> bool {
        wear(self.hand_mut(), by)
    }
    /// Picks an item from the creative list: selects it on the bar if it is there, else replaces what is held.
    pub fn pick(&mut self, item: u16) {
        if let Some(i) = self.slots[..BAR].iter().position(|s| !s.empty() && s.item == item) {
            self.held = i;
            return;
        }
        if !self.hand().empty() && let Some(i) = self.slots[..BAR].iter().position(Stack::empty) {
            self.held = i;
        }
        self.slots[self.held] = Stack::new(item, most(item));
    }
    /// Armour points and toughness.
    pub fn guard(&self) -> (f32, f32) {
        self.armor.iter().filter_map(|s| s.info()?.armor).fold((0.0, 0.0), |a, p| (a.0 + p.1 as f32, a.1 + p.2))
    }
}
pub fn wear(s: &mut Stack, by: u16) -> bool {
    let lasts = s.thing().map_or(0, |t| t.item().lasts);
    if lasts == 0 {
        return false;
    }
    s.worn += by;
    let broke = s.worn >= lasts;
    if broke {
        *s = Stack::default();
    }
    broke
}

/// Whether what is held gives a block's loot.
pub fn gets(block: &Info, held: Option<Thing>) -> bool {
    !block.needs_tool || held.is_some_and(|t| t.item().tool == block.tool && t.item().tier >= block.tier)
}
/// The share of a block one tick of mining takes away; 1 or more breaks it at once. As Horizon's `mining.rs`:
/// `Player.getDestroySpeed` and `BlockBehaviour.getDestroyProgress`.
/// `keen` is what the enchantment adds to a tool's speed.
pub fn mining(block: &Info, held: Option<Thing>, on_ground: bool, under_water: bool, keen: f32) -> f32 {
    if block.hardness < 0.0 {
        return 0.0;
    }
    if block.hardness == 0.0 {
        return 1.0;
    }
    let mut speed = held.map(Thing::item).filter(|i| i.tool != Tool::None && i.tool == block.tool).map_or(1.0, |i| i.speed);
    if let Some(i) = held.map(Thing::item) {
        speed = match i.tool {
            Tool::Sword if block.block == "cobweb" => 15.0,
            Tool::Shears if block.block.ends_with("leaves") || block.block == "cobweb" => 15.0,
            Tool::Shears if block.block.ends_with("_wool") => 5.0,
            _ => speed,
        };
    }
    if speed > 1.0 {
        speed += keen;
    }
    if under_water {
        speed *= 0.2;
    }
    if !on_ground {
        speed /= 5.0;
    }
    speed / block.hardness / if gets(block, held) { 30.0 } else { 100.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ticks(p: f32) -> i32 {
        (1.0 / p).ceil() as i32
    }
    #[test]
    fn blocks_break_in_minecrafts_times() {
        let b = Blocks::new(&crate::blocks::tests::states());
        let of = |n: &str| b.get(b.item(n).unwrap());
        // Its published times: stone by hand 7.5 s, with iron 0.4 s; dirt by hand 0.75 s.
        assert_eq!(ticks(mining(of("stone"), None, true, false, 0.0)), 150);
        assert_eq!(ticks(mining(of("stone"), Thing::named("iron_pickaxe"), true, false, 0.0)), 8);
        assert_eq!(ticks(mining(of("dirt"), None, true, false, 0.0)), 15);
        assert_eq!(ticks(mining(of("dirt"), None, false, false, 0.0)), 75);
        assert_eq!(mining(of("bedrock"), Thing::named("iron_pickaxe"), true, false, 0.0), 0.0);
        assert!(mining(of("torch"), None, false, false, 0.0) >= 1.0);
    }
    #[test]
    fn stacks_fill_before_new_ones_start() {
        let mut i = Inventory::default();
        assert_eq!(i.add(1, 60), 0);
        assert_eq!(i.add(2, 1), 0);
        assert_eq!(i.add(1, 10), 0);
        assert_eq!((i.slots[0], i.slots[1], i.slots[2]), (Stack::new(1, 64), Stack::new(2, 1), Stack::new(1, 6)));
        i.slots.fill(Stack::new(2, 64));
        assert_eq!(i.add(1, 5), 5);
        // A tool never stacks.
        let mut i = Inventory::default();
        i.add(Thing::named("iron_sword").unwrap().id(), 2);
        assert_eq!((i.slots[0].count, i.slots[1].count), (1, 1));
    }
    #[test]
    fn every_item_is_found_by_its_name() {
        let b = Blocks::new(&crate::blocks::tests::states());
        for item in b.items.iter().copied().chain(Thing::all().map(Thing::id)) {
            assert_eq!(by_name(&b, &name(&b, item)), Some(item));
        }
    }
}
