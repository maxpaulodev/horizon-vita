//! What breaking a block or killing a mob gives: the game's loot tables, brought to the parts that matter without
//! enchantments.
use crate::format::{In, Out, bad};
use crate::random::Random;
use std::io;

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    Always,
    Never,
    /// The tool shears.
    Shears,
    Chance(f32),
    /// Properties of the block's state, or of the mob: `fire`, `player`, `color`, `sheared`.
    Is(Vec<(String, String)>),
    Not(Box<When>),
    Any(Vec<When>),
    All(Vec<When>),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Count {
    Between(f32, f32),
    /// So many tries, each with this chance.
    Tries(u8, f32),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// An item, and what sets or adds to its count.
    Item { name: String, when: When, counts: Vec<(When, bool, Count)>, smelts: bool },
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
    /// Each with how often it comes up beside the others.
    pub entries: Vec<(u16, Entry)>,
}

pub struct Case<'a> {
    pub shears: bool,
    pub is: &'a dyn Fn(&str) -> Option<&'a str>,
}
impl When {
    fn holds(&self, c: &Case, r: &mut Random) -> bool {
        match self {
            Self::Always => true,
            Self::Never => false,
            Self::Shears => c.shears,
            Self::Chance(p) => r.float() < *p,
            // What a state does not tell is as the table wants it.
            Self::Is(all) => all.iter().all(|(k, v)| (c.is)(k).is_none_or(|s| s == v)),
            Self::Not(w) => !w.holds(c, r),
            Self::Any(l) => l.iter().any(|w| w.holds(c, r)),
            Self::All(l) => l.iter().all(|w| w.holds(c, r)),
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
            _ => return Err(bad("unknown loot condition")),
        })
    }
}
impl Count {
    fn roll(self, r: &mut Random) -> i32 {
        match self {
            Self::Between(a, b) => a as i32 + r.int((b - a).max(0.0) as i32 + 1),
            Self::Tries(n, p) => (0..n).filter(|_| r.float() < p).count() as i32,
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
impl Entry {
    fn give(&self, c: &Case, r: &mut Random, out: &mut Vec<(String, u8)>) -> bool {
        match self {
            Self::Nothing => true,
            Self::Item { name, when, counts, smelts } => {
                if !when.holds(c, r) {
                    return false;
                }
                let mut n = 1;
                for (w, add, count) in counts {
                    if w.holds(c, r) {
                        let k = count.roll(r);
                        n = if *add { n + k } else { k };
                    }
                }
                let name = if *smelts && (c.is)("fire") == Some("true") { format!("cooked_{name}") } else { name.clone() };
                if n > 0 {
                    out.push((name, n.min(64) as u8));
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
            Self::Item { name, when, counts, smelts } => {
                o.u8(*smelts as u8);
                o.text(name);
                when.write(o);
                o.u8(counts.len() as u8);
                for (w, add, c) in counts {
                    w.write(o);
                    o.u8(*add as u8);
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
            k @ (0 | 1) => Self::Item {
                name: i.text()?,
                when: When::read(i, deep)?,
                counts: (0..i.u8()?).map(|_| Ok((When::read(i, deep)?, i.u8()? != 0, Count::read(i)?))).collect::<io::Result<_>>()?,
                smelts: k == 1,
            },
            2 => Self::First(When::read(i, deep)?, (0..i.u8()?).map(|_| Self::read(i, deep)).collect::<io::Result<_>>()?),
            3 => Self::Table(When::read(i, deep)?, read_deep(i, deep)?),
            4 => Self::Nothing,
            _ => return Err(bad("unknown loot entry")),
        })
    }
}
pub(crate) fn write(pools: &[Pool], o: &mut Out) {
    o.u8(pools.len() as u8);
    for p in pools {
        p.when.write(o);
        p.rolls.write(o);
        o.u8(p.entries.len() as u8);
        for (weight, e) in &p.entries {
            o.u16(*weight);
            e.write(o);
        }
    }
}
pub(crate) fn read(i: &mut In) -> io::Result<Vec<Pool>> {
    read_deep(i, 12)
}
fn read_deep(i: &mut In, deep: u8) -> io::Result<Vec<Pool>> {
    (0..i.u8()?).map(|_| Ok(Pool { when: When::read(i, deep)?, rolls: Count::read(i)?, entries: (0..i.u8()?).map(|_| Ok((i.u16()?, Entry::read(i, deep)?))).collect::<io::Result<_>>()? })).collect()
}
/// Names and counts of what comes out.
pub fn roll(pools: &[Pool], c: &Case, r: &mut Random) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    for p in pools.iter().filter(|p| !p.entries.is_empty()) {
        if !p.when.holds(c, r) {
            continue;
        }
        for _ in 0..p.rolls.roll(r) {
            let all: i32 = p.entries.iter().map(|e| e.0 as i32).sum();
            let mut at = if p.entries.len() > 1 { r.int(all.max(1)) } else { 0 };
            let one = p.entries.iter().find(|e| {
                at -= e.0 as i32;
                at < 0
            });
            one.unwrap_or(&p.entries[0]).1.give(c, r, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheat_gives_seeds_until_it_is_ripe() {
        let item = |name: &str, when, counts| Entry::Item { name: name.into(), when, counts, smelts: false };
        let ripe = || When::Is(vec![("age".into(), "7".into())]);
        let table = vec![
            Pool { when: When::Always, rolls: Count::Between(1.0, 1.0), entries: vec![(1, Entry::First(When::Always, vec![item("wheat", ripe(), vec![]), item("wheat_seeds", When::Always, vec![])]))] },
            Pool { when: ripe(), rolls: Count::Between(1.0, 1.0), entries: vec![(1, item("wheat_seeds", When::Always, vec![(When::Always, true, Count::Tries(3, 0.57))]))] },
        ];
        // As it comes back from a file.
        let mut o = Out(Vec::new());
        write(&table, &mut o);
        let back = read(&mut In(&o.0)).unwrap();
        assert_eq!(back, table);
        let mut r = Random::new(1);
        let mut of = |age: &'static str| roll(&back, &Case { shears: false, is: &move |k| (k == "age").then_some(age) }, &mut r);
        assert_eq!(of("3"), [("wheat_seeds".into(), 1)]);
        for _ in 0..50 {
            let got = of("7");
            assert_eq!(got[0], ("wheat".into(), 1));
            assert!((1..=4).contains(&got[1].1));
        }
        assert!(read(&mut In(&o.0[..o.0.len() - 3])).is_err());
    }
    #[test]
    fn rare_things_come_rarely() {
        let item = |name: &str| Entry::Item { name: name.into(), when: When::Always, counts: vec![], smelts: false };
        let table = [Pool { when: When::Always, rolls: Count::Between(1.0, 1.0), entries: vec![(15, item("bread")), (1, item("diamond")), (4, Entry::Nothing)] }];
        let mut r = Random::new(3);
        let mut seen = [0; 3];
        for _ in 0..4000 {
            let got = roll(&table, &Case { shears: false, is: &|_| None }, &mut r);
            seen[got.first().map_or(2, |g| (g.0 == "diamond") as usize)] += 1;
        }
        assert!((2850..3150).contains(&seen[0]) && (140..270).contains(&seen[1]) && (680..920).contains(&seen[2]), "{seen:?}");
    }
}
