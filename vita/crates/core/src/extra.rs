//! What a stack is besides its item, its count and its wear: enchantments, a name, what a bundle holds, which potion it
//! is, and so on (`DataComponentPatch`). Few stacks have any, so a stack only carries a number, and what it stands for
//! lies here once for all that are alike. Two stacks are alike when their numbers are.
use crate::blocks::Blocks;
use crate::items::{self, Stack};
use crate::wares;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct More(u32);

/// A star of a firework (`FireworkExplosion`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Burst {
    /// Small ball, large ball, star, creeper, burst.
    pub shape: u8,
    pub colors: Vec<u32>,
    pub fades: Vec<u32>,
    pub trail: bool,
    pub twinkle: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Extra {
    /// Which enchantments, by their places in [`wares::enchants`], and how strong; those a book keeps, too.
    pub enchants: Vec<(u8, u8)>,
    /// What somebody has named it.
    pub name: String,
    /// 1 and its place in `potions::POTIONS`.
    pub potion: u8,
    /// Effects of its own, as those of a stew: which, ticks, and how much stronger than usual.
    pub effects: Vec<(u8, i32, u8)>,
    /// What is in it, and where: a bundle, a shulker box, a loaded crossbow.
    pub inside: Vec<(u8, Stack)>,
    /// 1 and the number of its map.
    pub map: u32,
    /// Dyed: 1 in the topmost byte and the color.
    pub color: u32,
    /// The lodestone a compass follows.
    pub target: Option<[i32; 3]>,
    /// How often an anvil has worked on it, as what that adds to the price.
    pub work: u16,
    /// Material and pattern of a trim, by their places in [`wares`].
    pub trim: Option<(u8, u8)>,
    /// The layers of a banner or a shield: pattern and color.
    pub layers: Vec<(u8, u8)>,
    /// A shield's ground color, 1 and the color.
    pub ground: u8,
    pub pages: Vec<String>,
    /// Who signed the book.
    pub author: String,
    /// How long a rocket flies.
    pub flight: u8,
    pub bursts: Vec<Burst>,
    /// 1 and which sound a goat horn makes.
    pub horn: u8,
    /// The four sides of a pot: 0 brick, else 1 and the place of the sherd.
    pub sherds: [u8; 4],
    /// 1 and which picture a painting is to be.
    pub picture: u8,
    /// Bees and honey of a hive that was taken away whole; the strength of an ominous bottle.
    pub kept: [u8; 2],
}
impl Extra {
    pub fn is_none(&self) -> bool {
        *self == Extra::default()
    }
    pub fn level(&self, enchant: u8) -> u8 {
        self.enchants.iter().find(|e| e.0 == enchant).map_or(0, |e| e.1)
    }
    /// Gives it an enchantment, or takes it off at level 0.
    pub fn enchant(&mut self, enchant: u8, level: u8) {
        self.enchants.retain(|e| e.0 != enchant);
        if level > 0 {
            self.enchants.push((enchant, level));
            self.enchants.sort_unstable();
        }
    }
}

type Table = (Vec<Arc<Extra>>, HashMap<Arc<Extra>, u32>);
static TABLE: LazyLock<RwLock<Table>> = LazyLock::new(|| RwLock::new((vec![Arc::default()], HashMap::new())));

impl More {
    pub fn of(e: Extra) -> More {
        if e.is_none() {
            return More(0);
        }
        let mut t = TABLE.write().unwrap_or_else(|e| e.into_inner());
        if let Some(&i) = t.1.get(&e) {
            return More(i);
        }
        let (i, e) = (t.0.len() as u32, Arc::new(e));
        t.0.push(e.clone());
        t.1.insert(e, i);
        More(i)
    }
    pub fn get(self) -> Arc<Extra> {
        let t = TABLE.read().unwrap_or_else(|e| e.into_inner());
        t.0.get(self.0 as usize).unwrap_or(&t.0[0]).clone()
    }
    pub fn none(self) -> bool {
        self.0 == 0
    }
}

/// `ItemStack.hasFoil`.
pub fn shines(s: &Stack) -> bool {
    !s.more.none() && !s.more.get().enchants.is_empty() || matches!(s.name(), "enchanted_book" | "enchanted_golden_apple" | "experience_bottle" | "written_book" | "nether_star" | "end_crystal" | "debug_stick")
}
/// Text that has none of the marks this file uses.
pub fn hide(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.chars() {
        if b.is_ascii_control() || matches!(b, ' ' | '%' | ',' | ';' | '=' | ':') {
            o += &format!("%{:02x}", b as u32);
        } else {
            o.push(b);
        }
    }
    o
}
pub fn show(s: &str) -> String {
    let mut o = String::new();
    let mut c = s.chars();
    while let Some(b) = c.next() {
        if b != '%' {
            o.push(b);
            continue;
        }
        let n: String = c.by_ref().take(2).collect();
        o.extend(u32::from_str_radix(&n, 16).ok().and_then(char::from_u32));
    }
    o
}
/// A stack as a word: `count,item,wear` and what else it is.
pub fn write(blocks: &Blocks, s: &Stack) -> String {
    format!("{},{},{},{}", s.count, items::name(blocks, s.item), s.worn, hide(&text(blocks, s.more)))
}
pub fn read(blocks: &Blocks, s: &str) -> Option<Stack> {
    let mut p = s.split(',');
    let count: u8 = p.next()?.parse().ok()?;
    let item = items::by_name(blocks, p.next()?)?;
    let worn = p.next()?.parse().ok()?;
    Some(Stack { item, count: count.min(items::most(item)), worn, more: parse(blocks, &show(p.next().unwrap_or(""))) })
}

/// All of it as one word, empty for nothing.
pub fn text(blocks: &Blocks, more: More) -> String {
    if more.none() {
        return String::new();
    }
    let e = more.get();
    let mut o: Vec<String> = Vec::new();
    let all = wares::enchants();
    if !e.enchants.is_empty() {
        o.push(format!("e={}", e.enchants.iter().filter_map(|&(i, l)| Some(format!("{}:{l}", all.get(i as usize)?.name))).collect::<Vec<_>>().join(",")));
    }
    let mut word = |k: &str, s: &str| {
        if !s.is_empty() {
            o.push(format!("{k}={}", hide(s)));
        }
    };
    word("n", &e.name);
    word("a", &e.author);
    if let Some(p) = (e.potion as usize).checked_sub(1).and_then(|i| wares::potions().get(i)) {
        word("p", p.id);
    }
    if !e.effects.is_empty() {
        o.push(format!("f={}", e.effects.iter().map(|f| format!("{}:{}:{}", wares::effects()[f.0 as usize].id, f.1, f.2)).collect::<Vec<_>>().join(",")));
    }
    for (i, s) in &e.inside {
        o.push(format!("i={i}:{}", hide(&write(blocks, s))));
    }
    let mut number = |k: &str, n: u32| {
        if n > 0 {
            o.push(format!("{k}={n}"));
        }
    };
    number("m", e.map);
    number("c", e.color);
    number("w", e.work as u32);
    number("g", e.ground as u32);
    number("l", e.flight as u32);
    number("h", e.horn as u32);
    if let Some(t) = e.target {
        o.push(format!("t={}:{}:{}", t[0], t[1], t[2]));
    }
    let named = |l: &[String], i: u8| l.get(i as usize).cloned().unwrap_or_default();
    if let Some((m, p)) = e.trim {
        o.push(format!("r={}:{}", named(&wares::lists().materials, m), named(&wares::lists().trims, p)));
    }
    if !e.layers.is_empty() {
        o.push(format!("y={}", e.layers.iter().map(|l| format!("{}:{}", named(&wares::lists().patterns, l.0), l.1)).collect::<Vec<_>>().join(",")));
    }
    o.extend(e.pages.iter().map(|p| format!("b={}", hide(p))));
    for b in &e.bursts {
        let list = |l: &[u32]| l.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(":");
        o.push(format!("x={},{},{},{},{}", b.shape, b.trail as u8, b.twinkle as u8, list(&b.colors), list(&b.fades)));
    }
    if e.sherds != [0; 4] {
        o.push(format!("s={}", e.sherds.iter().map(|&s| if s == 0 { "brick".into() } else { named(&wares::lists().sherds, s - 1) }).collect::<Vec<_>>().join(":")));
    }
    if let Some(p) = (e.picture as usize).checked_sub(1).and_then(|i| wares::lists().paintings.get(i)) {
        o.push(format!("q={}", p.name));
    }
    if e.kept != [0; 2] {
        o.push(format!("k={}:{}", e.kept[0], e.kept[1]));
    }
    o.join(";")
}
pub fn parse(blocks: &Blocks, s: &str) -> More {
    let mut e = Extra::default();
    let place = |l: &[String], n: &str| l.iter().position(|x| x == n).map(|i| i as u8);
    for (k, v) in s.split(';').filter_map(|p| p.split_once('=')) {
        let n = || v.parse::<u32>().unwrap_or(0);
        match k {
            "e" => {
                for (name, level) in v.split(',').filter_map(|p| p.split_once(':')) {
                    if let (Some(i), Ok(l)) = (wares::enchant(name), level.parse()) {
                        e.enchant(i, l);
                    }
                }
            }
            "n" => e.name = show(v),
            "a" => e.author = show(v),
            "p" => e.potion = wares::potion(&show(v)),
            "f" => {
                for f in v.split(',') {
                    let mut p = f.split(':');
                    if let (Some(i), Some(Ok(t)), Some(Ok(a))) = (p.next().and_then(wares::effect), p.next().map(str::parse), p.next().map(str::parse)) {
                        e.effects.push((i, t, a));
                    }
                }
            }
            "i" => {
                if let Some((at, what)) = v.split_once(':') && let (Ok(at), Some(s)) = (at.parse(), read(blocks, &show(what))) {
                    e.inside.push((at, s));
                }
            }
            "m" => e.map = n(),
            "c" => e.color = n(),
            "w" => e.work = n() as u16,
            "g" => e.ground = n() as u8,
            "l" => e.flight = n() as u8,
            // A number, or the sound's own name.
            "h" => e.horn = v.parse().unwrap_or_else(|_| wares::lists().horns.iter().position(|h| h.name == v).map_or(0, |i| i as u8 + 1)),
            "q" => e.picture = wares::lists().paintings.iter().position(|p| p.name == v).map_or(0, |i| i as u8 + 1),
            "t" => {
                let p: Vec<i32> = v.split(':').filter_map(|v| v.parse().ok()).collect();
                e.target = p.try_into().ok();
            }
            "r" => {
                let (m, p) = v.split_once(':').unwrap_or_default();
                e.trim = place(&wares::lists().materials, m).zip(place(&wares::lists().trims, p));
            }
            "y" => e.layers = v.split(',').filter_map(|l| l.split_once(':')).filter_map(|(p, c)| Some((place(&wares::lists().patterns, p)?, c.parse().ok()?))).collect(),
            "b" => e.pages.push(show(v)),
            "x" => {
                let p: Vec<&str> = v.split(',').collect();
                let list = |s: Option<&&str>| s.into_iter().flat_map(|s| s.split(':')).filter_map(|c| c.parse().ok()).collect();
                let is = |i: usize| p.get(i) == Some(&"1");
                e.bursts.push(Burst { shape: p[0].parse().unwrap_or(0), trail: is(1), twinkle: is(2), colors: list(p.get(3)), fades: list(p.get(4)) });
            }
            "s" => v.split(':').zip(&mut e.sherds).for_each(|(n, s)| *s = place(&wares::lists().sherds, n).map_or(0, |i| i + 1)),
            "k" => v.split(':').zip(&mut e.kept).for_each(|(n, k)| *k = n.parse().unwrap_or(0)),
            _ => {}
        }
    }
    More::of(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_a_stack_is_reads_back_as_written() {
        let b = Blocks::new(&crate::blocks::tests::states());
        let inner = Stack { more: More::of(Extra { name: "a, b; c = d: 100%".into(), ..Default::default() }), ..Stack::new(b.item("stone").unwrap(), 5) };
        let e = Extra {
            name: "Minha bolsa\nç".into(),
            effects: vec![(2, 160, 1)],
            inside: vec![(0, inner), (7, Stack::new(b.item("dirt").unwrap(), 64))],
            map: 4,
            target: Some([-5, 64, 1200]),
            work: 7,
            pages: vec!["um; dois".into(), String::new()],
            author: "Eu".into(),
            bursts: vec![Burst { shape: 2, colors: vec![1, 0xffffff], fades: vec![], trail: true, twinkle: false }],
            potion: wares::potion("long_swiftness"),
            kept: [3, 5],
            ..Default::default()
        };
        assert!(e.potion > 0);
        let more = More::of(e.clone());
        assert_eq!(more, More::of(e));
        let all = Stack { more, worn: 3, ..Stack::new(b.item("oak_planks").unwrap(), 1) };
        let word = write(&b, &all);
        assert!(!word.contains([' ', '\n']));
        assert_eq!(read(&b, &word), Some(all));
        assert_eq!(parse(&b, ""), More::default());
    }
}
