//! What breaking a block, killing a mob or opening a chest gives: the game's loot tables, with every condition and
//! every change they use (`LootTable`, `LootItemConditions`, `LootItemFunctions`).
use crate::enchant;
use crate::extra::{Extra, More};
use crate::format::{In, Out, bad};
use crate::items::{self, Stack};
use crate::random::Random;
use crate::wares;
use std::io;

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    Always,
    Never,
    /// The tool shears.
    Shears,
    Chance(f32),
    /// Properties of the block's state, or of what the table is about: `fire`, `player`, `color`, `sheared`, `size`,
    /// `biome` and so on. A value may name several, divided by `|`.
    Is(Vec<(String, String)>),
    Not(Box<When>),
    Any(Vec<When>),
    All(Vec<When>),
    /// The tool takes blocks as they are.
    Silk,
    /// By the fortune of the tool.
    Fortune(Vec<f32>),
    /// Without looting, with its first level, and more for each after.
    Looting(f32, f32, f32),
    /// The tool is one of these.
    Tool(Vec<String>),
    /// `survives_explosion`.
    Whole,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Count {
    Between(f32, f32),
    /// So many tries, each with this chance.
    Tries(u8, f32),
}
/// What a table does to what comes out of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Sets its count, or adds to it.
    Count(bool, Count),
    /// `apply_bonus` with the formula of ores.
    Ores,
    /// The same with that of glowstone and its like: so many more for each level of fortune.
    More(u8),
    /// That of crops: so many tries more than there are levels.
    Crops(u8, f32),
    /// So many more for each level of looting, but no more than that in all, unless it is 0.
    Looting(Count, u8),
    Limit(u8, u8),
    /// `explosion_decay`.
    Decay,
    Smelt,
    /// The share of its uses that is left.
    Left(f32, f32),
    /// `enchant_randomly`: one of these.
    Enchant(Vec<u8>),
    /// `enchant_with_levels`.
    Levels(Count, Vec<u8>),
    Set(Vec<(u8, u8)>),
    Potion(String),
    /// One of these, for so many ticks.
    Stew(Vec<(u8, f32, f32)>),
    Ominous(f32, f32),
    Horn(Vec<u8>),
    /// A map to a structure; it is drawn when somebody finds it.
    Chart(Chart),
    Trim(u8, u8),
    /// One of these.
    Potions(Vec<u8>),
    /// Coloured with one dye, and this often with one more.
    Dyes(Count),
}
/// `exploration_map`: the structures, the mark, how large a place it shows, whether one that is on a map already does not
/// count, and how far it is looked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    pub to: Vec<String>,
    pub kind: String,
    pub zoom: u8,
    pub fresh: bool,
    pub radius: u8,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// An item, and what is done to it.
    Item { name: String, when: When, changes: Vec<(When, Change)> },
    /// The first of these that holds.
    First(When, Vec<Entry>),
    /// All of a table.
    Table(When, Vec<Pool>),
    Nothing,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Pool {
    pub when: When,
    pub rolls: Count,
    /// Each with how often it comes up beside the others, and how much luck adds to that.
    pub entries: Vec<(u16, i8, Entry)>,
}
/// Something that came out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub name: String,
    pub count: u8,
    /// The share of its uses that is left.
    pub left: Option<f32>,
    pub extra: Extra,
    /// What a map is to show.
    pub chart: Option<Chart>,
    /// At which level it was enchanted, which a trader asks for.
    pub dear: i32,
}
impl Found {
    pub fn stack(&self, blocks: &crate::blocks::Blocks) -> Option<Stack> {
        let item = items::by_name(blocks, &self.name)?;
        let lasts = items::item(item).map_or(0, |i| i.lasts);
        Some(Stack { item, count: self.count, worn: self.left.map_or(0, |l| ((1.0 - l) * lasts as f32) as u16), more: More::of(self.extra.clone()) })
    }
}

pub struct Case<'a> {
    pub is: &'a dyn Fn(&str) -> Option<&'a str>,
    /// What broke the block.
    pub tool: Stack,
    pub looting: u8,
    pub luck: f32,
    /// How strong the explosion was that did it, where such loses things.
    pub blast: Option<f32>,
}
impl Default for Case<'_> {
    fn default() -> Self {
        Self { is: &|_| None, tool: Stack::default(), looting: 0, luck: 0.0, blast: None }
    }
}
impl When {
    fn holds(&self, c: &Case, r: &mut Random) -> bool {
        match self {
            Self::Always => true,
            Self::Never => false,
            Self::Shears => c.tool.name() == "shears",
            Self::Chance(p) => r.float() < *p,
            // What a state does not tell is as the table wants it.
            Self::Is(all) => all.iter().all(|(k, v)| (c.is)(k).is_none_or(|s| v.split('|').any(|v| v == s))),
            Self::Not(w) => !w.holds(c, r),
            Self::Any(l) => l.iter().any(|w| w.holds(c, r)),
            Self::All(l) => l.iter().all(|w| w.holds(c, r)),
            Self::Silk => enchant::of(&c.tool, "silk_touch") > 0,
            Self::Fortune(l) => l.get((enchant::of(&c.tool, "fortune") as usize).min(l.len().saturating_sub(1))).is_some_and(|p| r.float() < *p),
            Self::Looting(none, first, more) => r.float() < if c.looting == 0 { *none } else { first + more * (c.looting - 1) as f32 },
            Self::Tool(l) => l.iter().any(|n| n == c.tool.name()),
            Self::Whole => c.blast.is_none_or(|b| r.float() <= 1.0 / b),
        }
    }
    fn write(&self, o: &mut Out) {
        let list = |o: &mut Out, l: &[When]| {
            o.u8(l.len() as u8);
            l.iter().for_each(|w| w.write(o));
        };
        match self {
            Self::Always => o.u8(0),
            Self::Never => o.u8(1),
            Self::Shears => o.u8(2),
            Self::Chance(p) => {
                o.u8(3);
                o.f32(*p);
            }
            Self::Is(all) => {
                o.u8(4);
                o.u8(all.len() as u8);
                all.iter().for_each(|(k, v)| {
                    o.text(k);
                    o.text(v);
                });
            }
            Self::Not(w) => {
                o.u8(5);
                w.write(o);
            }
            Self::Any(l) => {
                o.u8(6);
                list(o, l);
            }
            Self::All(l) => {
                o.u8(7);
                list(o, l);
            }
            Self::Silk => o.u8(8),
            Self::Fortune(l) => {
                o.u8(9);
                o.u8(l.len() as u8);
                l.iter().for_each(|&v| o.f32(v));
            }
            Self::Looting(a, b, c) => {
                o.u8(10);
                [a, b, c].iter().for_each(|&&v| o.f32(v));
            }
            Self::Tool(l) => {
                o.u8(11);
                o.u8(l.len() as u8);
                l.iter().for_each(|n| o.text(n));
            }
            Self::Whole => o.u8(12),
        }
    }
    fn read(i: &mut In, deep: u8) -> io::Result<Self> {
        let deep = deep.checked_sub(1).ok_or_else(|| bad("loot nested too deep"))?;
        Ok(match i.u8()? {
            0 => Self::Always,
            1 => Self::Never,
            2 => Self::Shears,
            3 => Self::Chance(i.f32()?),
            4 => Self::Is((0..i.u8()?).map(|_| Ok((i.text()?, i.text()?))).collect::<io::Result<_>>()?),
            5 => Self::Not(Box::new(Self::read(i, deep)?)),
            6 => Self::Any((0..i.u8()?).map(|_| Self::read(i, deep)).collect::<io::Result<_>>()?),
            7 => Self::All((0..i.u8()?).map(|_| Self::read(i, deep)).collect::<io::Result<_>>()?),
            8 => Self::Silk,
            9 => Self::Fortune((0..i.u8()?).map(|_| i.f32()).collect::<io::Result<_>>()?),
            10 => Self::Looting(i.f32()?, i.f32()?, i.f32()?),
            11 => Self::Tool((0..i.u8()?).map(|_| i.text()).collect::<io::Result<_>>()?),
            12 => Self::Whole,
            _ => return Err(bad("unknown loot condition")),
        })
    }
}
impl Count {
    pub fn roll(self, r: &mut Random) -> i32 {
        match self {
            Self::Between(a, b) => a as i32 + r.int((b - a).max(0.0) as i32 + 1),
            Self::Tries(n, p) => (0..n).filter(|_| r.float() < p).count() as i32,
        }
    }
    fn part(self, r: &mut Random) -> f32 {
        match self {
            Self::Between(a, b) => a + (b - a) * r.float(),
            n => n.roll(r) as f32,
        }
    }
    fn write(self, o: &mut Out) {
        match self {
            Self::Between(a, b) => {
                o.u8(0);
                o.f32(a);
                o.f32(b);
            }
            Self::Tries(n, p) => {
                o.u8(1);
                o.u8(n);
                o.f32(p);
            }
        }
    }
    fn read(i: &mut In) -> io::Result<Self> {
        Ok(if i.u8()? == 0 {
            let (a, b) = (i.f32()?, i.f32()?);
            if !(-16.0..=64.0).contains(&a) || !(a..=64.0).contains(&b) {
                return Err(bad("bad loot count"));
            }
            Self::Between(a, b)
        } else {
            Self::Tries(i.u8()?, i.f32()?)
        })
    }
}
impl Change {
    fn apply(&self, f: &mut Found, n: &mut i32, c: &Case, r: &mut Random) {
        let fortune = || enchant::of(&c.tool, "fortune") as i32;
        match self {
            Self::Count(add, count) => {
                let k = count.roll(r);
                *n = if *add { *n + k } else { k };
            }
            Self::Ores => {
                let level = fortune();
                if level > 0 {
                    *n *= (r.int(level + 2) - 1).max(0) + 1;
                }
            }
            Self::More(k) => *n += r.int(*k as i32 * fortune() + 1),
            Self::Crops(k, p) => *n += (0..*k as i32 + fortune()).filter(|_| r.float() < *p).count() as i32,
            Self::Looting(count, most) => {
                if c.looting > 0 {
                    *n += (count.part(r) * c.looting as f32).round() as i32;
                    if *most > 0 {
                        *n = (*n).min(*most as i32);
                    }
                }
            }
            Self::Limit(a, b) => *n = (*n).clamp(*a as i32, *b as i32),
            Self::Decay => {
                if let Some(b) = c.blast {
                    *n = (0..*n).filter(|_| r.float() <= 1.0 / b).count() as i32;
                }
            }
            Self::Smelt => f.name = format!("cooked_{}", f.name).replace("cooked_potato", "baked_potato"),
            Self::Left(a, b) => f.left = Some(a + (b - a) * r.float()),
            Self::Enchant(list) => {
                let book = f.name.ends_with("book");
                let fits: Vec<u8> = list.iter().copied().filter(|&e| book || enchant::fits(&f.name, e)).collect();
                if !fits.is_empty() {
                    let e = fits[r.int(fits.len() as i32) as usize];
                    let level = 1 + r.int(wares::enchants()[e as usize].most as i32) as u8;
                    f.extra.enchant(e, level);
                    if book {
                        f.name = "enchanted_book".into();
                    }
                }
            }
            Self::Levels(count, list) => {
                let cost = count.roll(r);
                f.dear = cost;
                for (e, l) in enchant::choose(&f.name, cost, list, r) {
                    f.extra.enchant(e, l);
                }
                if f.name == "book" {
                    f.name = "enchanted_book".into();
                }
            }
            Self::Set(list) => list.iter().for_each(|&(e, l)| f.extra.enchant(e, l)),
            Self::Potion(p) => f.extra.potion = wares::potion(p),
            Self::Stew(list) => {
                if !list.is_empty() {
                    let (e, a, b) = list[r.int(list.len() as i32) as usize];
                    // `SetStewEffectFunction`: seconds, unless it is over at once.
                    let ticks = Count::Between(a, b).roll(r) * if wares::effects()[e as usize].instant { 1 } else { 20 };
                    f.extra.effects.push((e, ticks, 0));
                }
            }
            Self::Ominous(a, b) => f.extra.kept[0] = Count::Between(*a, *b).roll(r) as u8 + 1,
            Self::Horn(list) => {
                if !list.is_empty() {
                    f.extra.horn = list[r.int(list.len() as i32) as usize] + 1;
                }
            }
            Self::Chart(c) => f.chart = Some(c.clone()),
            Self::Dyes(n) => {
                let dyes: Vec<u8> = (0..1 + n.roll(r)).map(|_| r.int(16) as u8).collect();
                f.extra.color = 1 << 24 | crate::special::blend(None, &dyes);
            }
            Self::Potions(l) => f.extra.potion = l.get(r.int(l.len().max(1) as i32) as usize).copied().unwrap_or(0),
            Self::Trim(m, p) => f.extra.trim = Some((*m, *p)),
        }
    }
    fn write(&self, o: &mut Out) {
        let bytes = |o: &mut Out, l: &[u8]| {
            o.u8(l.len() as u8);
            l.iter().for_each(|&v| o.u8(v));
        };
        match self {
            Self::Count(add, c) => {
                o.u8(*add as u8);
                c.write(o);
            }
            Self::Ores => o.u8(2),
            Self::More(k) => {
                o.u8(3);
                o.u8(*k);
            }
            Self::Crops(k, p) => {
                o.u8(4);
                o.u8(*k);
                o.f32(*p);
            }
            Self::Looting(c, most) => {
                o.u8(5);
                c.write(o);
                o.u8(*most);
            }
            Self::Limit(a, b) => [6, *a, *b].iter().for_each(|&v| o.u8(v)),
            Self::Decay => o.u8(7),
            Self::Smelt => o.u8(8),
            Self::Left(a, b) => {
                o.u8(9);
                o.f32(*a);
                o.f32(*b);
            }
            Self::Enchant(l) => {
                o.u8(10);
                bytes(o, l);
            }
            Self::Levels(c, l) => {
                o.u8(11);
                c.write(o);
                bytes(o, l);
            }
            Self::Set(l) => {
                o.u8(12);
                bytes(o, &l.iter().flat_map(|e| [e.0, e.1]).collect::<Vec<_>>());
            }
            Self::Potion(p) => {
                o.u8(13);
                o.text(p);
            }
            Self::Stew(l) => {
                o.u8(14);
                o.u8(l.len() as u8);
                for &(e, a, b) in l {
                    o.u8(e);
                    o.f32(a);
                    o.f32(b);
                }
            }
            Self::Ominous(a, b) => {
                o.u8(15);
                o.f32(*a);
                o.f32(*b);
            }
            Self::Horn(l) => {
                o.u8(16);
                bytes(o, l);
            }
            Self::Chart(c) => {
                o.u8(17);
                o.text(&c.to.join("|"));
                o.text(&c.kind);
                [c.zoom, c.fresh as u8, c.radius].into_iter().for_each(|v| o.u8(v));
            }
            Self::Potions(l) => {
                o.u8(19);
                bytes(o, l);
            }
            Self::Dyes(n) => {
                o.u8(20);
                n.write(o);
            }
            Self::Trim(a, b) => {
                o.u8(18);
                o.u8(*a);
                o.u8(*b);
            }
        }
    }
    fn read(i: &mut In) -> io::Result<Self> {
        fn bytes(i: &mut In) -> io::Result<Vec<u8>> {
            let n = i.u8()? as usize;
            Ok(i.take(n)?.to_vec())
        }
        Ok(match i.u8()? {
            k @ (0 | 1) => Self::Count(k == 1, Count::read(i)?),
            2 => Self::Ores,
            3 => Self::More(i.u8()?),
            4 => Self::Crops(i.u8()?, i.f32()?),
            5 => Self::Looting(Count::read(i)?, i.u8()?),
            6 => Self::Limit(i.u8()?, i.u8()?),
            7 => Self::Decay,
            8 => Self::Smelt,
            9 => Self::Left(i.f32()?, i.f32()?),
            10 => Self::Enchant(bytes(i)?),
            11 => Self::Levels(Count::read(i)?, bytes(i)?),
            12 => Self::Set(bytes(i)?.chunks_exact(2).map(|c| (c[0], c[1])).collect()),
            13 => Self::Potion(i.text()?),
            14 => Self::Stew((0..i.u8()?).map(|_| Ok((i.u8()?.min(wares::effects().len() as u8 - 1), i.f32()?, i.f32()?))).collect::<io::Result<_>>()?),
            15 => Self::Ominous(i.f32()?, i.f32()?),
            16 => Self::Horn(bytes(i)?),
            17 => Self::Chart(Chart { to: i.text()?.split('|').map(str::to_string).collect(), kind: i.text()?, zoom: i.u8()?, fresh: i.u8()? != 0, radius: i.u8()? }),
            18 => Self::Trim(i.u8()?, i.u8()?),
            19 => Self::Potions(bytes(i)?),
            20 => Self::Dyes(Count::read(i)?),
            _ => return Err(bad("unknown loot change")),
        })
    }
}
impl Entry {
    fn give(&self, c: &Case, r: &mut Random, out: &mut Vec<Found>) -> bool {
        match self {
            Self::Nothing => true,
            Self::Item { name, when, changes } => {
                if !when.holds(c, r) {
                    return false;
                }
                let f = made(name, 1, changes, c, r);
                if f.count > 0 {
                    out.push(f);
                }
                true
            }
            Self::First(w, l) => w.holds(c, r) && l.iter().any(|e| e.give(c, r, out)),
            Self::Table(w, pools) => {
                let holds = w.holds(c, r);
                if holds {
                    out.extend(roll(pools, c, r));
                }
                holds
            }
        }
    }
    fn write(&self, o: &mut Out) {
        match self {
            Self::Item { name, when, changes } => {
                o.u8(0);
                o.text(name);
                when.write(o);
                o.u8(changes.len() as u8);
                for (w, c) in changes {
                    w.write(o);
                    c.write(o);
                }
            }
            Self::First(w, l) => {
                o.u8(2);
                w.write(o);
                o.u8(l.len() as u8);
                l.iter().for_each(|e| e.write(o));
            }
            Self::Table(w, pools) => {
                o.u8(3);
                w.write(o);
                write(pools, o);
            }
            Self::Nothing => o.u8(4),
        }
    }
    fn read(i: &mut In, deep: u8) -> io::Result<Self> {
        let deep = deep.checked_sub(1).ok_or_else(|| bad("loot nested too deep"))?;
        Ok(match i.u8()? {
            0 => Self::Item { name: i.text()?, when: When::read(i, deep)?, changes: (0..i.u8()?).map(|_| Ok((When::read(i, deep)?, Change::read(i)?))).collect::<io::Result<_>>()? },
            2 => Self::First(When::read(i, deep)?, (0..i.u8()?).map(|_| Self::read(i, deep)).collect::<io::Result<_>>()?),
            3 => Self::Table(When::read(i, deep)?, read_deep(i, deep)?),
            4 => Self::Nothing,
            _ => return Err(bad("unknown loot entry")),
        })
    }
}
pub(crate) fn write_changes(l: &[(When, Change)], o: &mut Out) {
    o.u8(l.len() as u8);
    for (w, c) in l {
        w.write(o);
        c.write(o);
    }
}
pub(crate) fn read_changes(i: &mut In) -> io::Result<Vec<(When, Change)>> {
    (0..i.u8()?).map(|_| Ok((When::read(i, 12)?, Change::read(i)?))).collect()
}
pub(crate) fn write(pools: &[Pool], o: &mut Out) {
    o.u8(pools.len() as u8);
    for p in pools {
        p.when.write(o);
        p.rolls.write(o);
        o.u8(p.entries.len() as u8);
        for (weight, luck, e) in &p.entries {
            o.u16(*weight);
            o.u8(*luck as u8);
            e.write(o);
        }
    }
}
pub(crate) fn read(i: &mut In) -> io::Result<Vec<Pool>> {
    read_deep(i, 12)
}
fn read_deep(i: &mut In, deep: u8) -> io::Result<Vec<Pool>> {
    (0..i.u8()?).map(|_| Ok(Pool { when: When::read(i, deep)?, rolls: Count::read(i)?, entries: (0..i.u8()?).map(|_| Ok((i.u16()?, i.u8()? as i8, Entry::read(i, deep)?))).collect::<io::Result<_>>()? })).collect()
}
/// What comes out.
/// Something with all that is done to it.
pub fn made(name: &str, count: u8, changes: &[(When, Change)], c: &Case, r: &mut Random) -> Found {
    let mut f = Found { name: name.into(), ..Default::default() };
    let mut n = count as i32;
    for (when, change) in changes {
        if when.holds(c, r) {
            change.apply(&mut f, &mut n, c, r);
        }
    }
    f.count = n.clamp(0, 255) as u8;
    f
}
pub fn roll(pools: &[Pool], c: &Case, r: &mut Random) -> Vec<Found> {
    let mut out = Vec::new();
    for p in pools.iter().filter(|p| !p.entries.is_empty()) {
        if !p.when.holds(c, r) {
            continue;
        }
        let weight = |e: &(u16, i8, Entry)| (e.0 as f32 + e.1 as f32 * c.luck).floor().max(0.0) as i32;
        for _ in 0..p.rolls.roll(r) {
            let all: i32 = p.entries.iter().map(weight).sum();
            let mut at = if p.entries.len() > 1 { r.int(all.max(1)) } else { 0 };
            let one = p.entries.iter().find(|e| {
                at -= weight(e);
                at < 0
            });
            one.unwrap_or(&p.entries[0]).2.give(c, r, &mut out);
        }
    }
    out
}
/// One of the game's tables by its name, as `gameplay/fishing`.
pub fn from(name: &str, c: &Case, r: &mut Random) -> Vec<Found> {
    let name = name.trim_start_matches("minecraft:");
    crate::pack::pack().and_then(|k| k.chests.iter().find(|t| t.0 == name)).map_or_else(Vec::new, |t| roll(&t.1, c, r))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheat_gives_seeds_until_it_is_ripe() {
        let item = |name: &str, when, changes| Entry::Item { name: name.into(), when, changes };
        let ripe = || When::Is(vec![("age".into(), "7".into())]);
        let table = vec![
            Pool { when: When::Always, rolls: Count::Between(1.0, 1.0), entries: vec![(1, 0, Entry::First(When::Always, vec![item("wheat", ripe(), vec![]), item("wheat_seeds", When::Always, vec![])]))] },
            Pool { when: ripe(), rolls: Count::Between(1.0, 1.0), entries: vec![(1, 0, item("wheat_seeds", When::Always, vec![(When::Always, Change::Crops(3, 0.57))]))] },
        ];
        // As it comes back from a file.
        let mut o = Out(Vec::new());
        write(&table, &mut o);
        let back = read(&mut In(&o.0)).unwrap();
        assert_eq!(back, table);
        let mut r = Random::new(1);
        let mut of = |age: &'static str| roll(&back, &Case { is: &move |k| (k == "age").then_some(age), ..Default::default() }, &mut r);
        assert_eq!(of("3"), [Found { name: "wheat_seeds".into(), count: 1, ..Default::default() }]);
        for _ in 0..50 {
            let got = of("7");
            assert_eq!((got[0].name.as_str(), got[0].count), ("wheat", 1));
            assert!((1..=4).contains(&got[1].count));
        }
        assert!(read(&mut In(&o.0[..o.0.len() - 3])).is_err());
    }
    #[test]
    fn rare_things_come_rarely() {
        let item = |name: &str| Entry::Item { name: name.into(), when: When::Always, changes: vec![] };
        let table = [Pool { when: When::Always, rolls: Count::Between(1.0, 1.0), entries: vec![(15, 0, item("bread")), (1, 0, item("diamond")), (4, 0, Entry::Nothing)] }];
        let mut r = Random::new(3);
        let mut seen = [0; 3];
        for _ in 0..4000 {
            let got = roll(&table, &Case::default(), &mut r);
            seen[got.first().map_or(2, |g| (g.name == "diamond") as usize)] += 1;
        }
        assert!((2850..3150).contains(&seen[0]) && (140..270).contains(&seen[1]) && (680..920).contains(&seen[2]), "{seen:?}");
    }
}
