//! What enchantments do and how they come onto things (`EnchantmentHelper`, `EnchantmentMenu`), with the numbers of the
//! game's own definitions.
use crate::items::{self, Stack};
use crate::mobs::Species;
use crate::random::Random;
use crate::wares::{self, enchants};

/// How strong an enchantment is on a stack; 0 without it. A book that only keeps it has none.
pub fn of(s: &Stack, name: &str) -> u8 {
    if s.empty() || s.more.none() || s.name() == "enchanted_book" {
        return 0;
    }
    wares::enchant(name).map_or(0, |e| s.more.get().level(e))
}
/// The most any of these has.
pub fn best(all: &[Stack], name: &str) -> u8 {
    all.iter().map(|s| of(s, name)).max().unwrap_or(0)
}
/// Whether an item can have it at all: an anvil and the loot ask that.
pub fn fits(item: &str, e: u8) -> bool {
    items::named(item).is_some_and(|i| i.takes.contains(&e))
}
/// `Enchantment.areCompatible`.
pub fn agree(a: u8, b: u8) -> bool {
    let of = |e: u8| enchants().get(e as usize);
    a != b && of(a).is_some_and(|e| !e.not.contains(&b)) && of(b).is_some_and(|e| !e.not.contains(&a))
}
fn weighted(list: &[(u8, u8)], r: &mut Random) -> (u8, u8) {
    let weight = |e: &(u8, u8)| enchants()[e.0 as usize].weight;
    let mut at = r.int(list.iter().map(weight).sum::<i32>().max(1));
    *list.iter().find(|e| {
        at -= weight(e);
        at < 0
    }).unwrap_or(&list[0])
}
/// `EnchantmentHelper.selectEnchantment`: what a thing gets for so many levels, out of these.
pub fn choose(item: &str, cost: i32, from: &[u8], r: &mut Random) -> Vec<(u8, u8)> {
    let Some(i) = items::named(item).filter(|i| i.enchantable > 0) else { return Vec::new() };
    let by = i.enchantable as i32 / 4 + 1;
    let cost = cost + 1 + r.int(by) + r.int(by);
    let span = (r.float() + r.float() - 1.0) * 0.15;
    let mut cost = ((cost as f32 + cost as f32 * span).round() as i32).max(1);
    let mut left: Vec<(u8, u8)> = from.iter().filter(|&e| item == "book" || i.usual.contains(e)).filter_map(|&e| {
        let what = &enchants()[e as usize];
        (1..=what.most).rev().find(|&l| what.costs(l).contains(&cost)).map(|l| (e, l))
    }).collect();
    let mut out = Vec::new();
    if left.is_empty() {
        return out;
    }
    out.push(weighted(&left, r));
    while r.int(50) <= cost {
        let last = out[out.len() - 1].0;
        left.retain(|e| agree(e.0, last));
        if left.is_empty() {
            break;
        }
        out.push(weighted(&left, r));
        cost /= 2;
    }
    out
}
/// All an enchanting table may give.
pub fn tabled() -> Vec<u8> {
    (0..enchants().len() as u8).filter(|&e| enchants()[e as usize].is('t')).collect()
}
/// `EnchantmentHelper.getEnchantmentCost`: what the three places of a table ask for beside so many shelves.
pub fn price(place: i32, shelves: i32, item: &str, r: &mut Random) -> i32 {
    if items::named(item).is_none_or(|i| i.enchantable == 0) {
        return 0;
    }
    let shelves = shelves.min(15);
    let n = r.int(8) + 1 + (shelves >> 1) + r.int(shelves + 1);
    match place {
        0 => (n / 3).max(1),
        1 => n * 2 / 3 + 1,
        _ => n.max(shelves * 2),
    }
}

/// `EntityTypeTags.SENSITIVE_TO_SMITE`: the undead.
pub fn undead(s: Species) -> bool {
    s.kind().undead
}
pub fn many_legged(s: Species) -> bool {
    matches!(s.name(), "bee" | "endermite" | "silverfish" | "spider" | "cave_spider")
}
/// `SENSITIVE_TO_IMPALING`.
pub fn aquatic(s: Species) -> bool {
    matches!(s.name(), "turtle" | "axolotl" | "guardian" | "elder_guardian" | "cod" | "pufferfish" | "salmon" | "tropical_fish" | "dolphin" | "squid" | "glow_squid" | "tadpole" | "nautilus" | "zombie_nautilus")
}
/// What a blow does besides the weapon's own damage. `fell`: how far one fell, for a mace.
pub fn bonus(s: &Stack, on: Option<Species>, fell: f32) -> f32 {
    if s.more.none() {
        return 0.0;
    }
    let l = |n| of(s, n) as f32;
    let sharp = l("sharpness");
    let mut b = if sharp > 0.0 { 0.5 + 0.5 * sharp } else { 0.0 };
    if let Some(on) = on {
        b += l("smite") * 2.5 * undead(on) as u8 as f32;
        b += l("bane_of_arthropods") * 2.5 * many_legged(on) as u8 as f32;
        b += l("impaling") * 2.5 * aquatic(on) as u8 as f32;
    }
    b + l("density") * 0.5 * fell
}
/// What strikes: some armour enchantments help only against some of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harm {
    Plain,
    Fire,
    Blast,
    Shot,
    Fall,
    /// Hunger, the void: nothing helps.
    Bare,
}
/// `CombatRules.getDamageAfterMagicAbsorb` with `EnchantmentHelper.getDamageProtection`.
pub fn shielded(damage: f32, armor: &[Stack], harm: Harm) -> f32 {
    if harm == Harm::Bare {
        return damage;
    }
    let points: u32 = armor.iter().filter(|s| !s.more.none()).map(|s| {
        let l = |n| of(s, n) as u32;
        l("protection") + match harm {
            Harm::Fire => l("fire_protection") * 2,
            Harm::Blast => l("blast_protection") * 2,
            Harm::Shot => l("projectile_protection") * 2,
            Harm::Fall => l("feather_falling") * 3,
            _ => 0,
        }
    }).sum();
    damage * (1.0 - points.min(20) as f32 / 25.0)
}
/// `EnchantmentHelper.processDurabilityChange`: how much of the wear unbreaking lets through.
pub fn worn(s: &Stack, by: u16, r: &mut Random) -> u16 {
    let level = of(s, "unbreaking") as f32;
    if level == 0.0 {
        return by;
    }
    let armor = s.thing().is_some_and(|t| t.item().armor.is_some());
    let spared = if armor { 0.4 * level / (level + 1.0) } else { level / (level + 1.0) };
    (0..by).filter(|_| r.float() >= spared).count() as u16
}
