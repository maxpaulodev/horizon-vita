//! What the game says of its items and enchantments, as the converter wrote it down from the player's own copy
//! (`convert::wares`): a line each. Without a pack there are none, and `items` goes by names alone.
pub use horizon_world::potions::Category;
use horizon_world::potions::{EFFECTS, EffectDef, POTIONS, PotionDef};
use std::collections::HashMap;
use std::sync::OnceLock;

/// An enchantment: `Enchantment.EnchantmentDefinition` and the tags it is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Enchant {
    pub name: String,
    pub most: u8,
    pub weight: i32,
    /// At the first level and for each after it.
    pub least: [i32; 2],
    pub largest: [i32; 2],
    pub anvil: i32,
    /// A letter for each: `t`able, `c`urse, t`r`easure, random `l`oot, tra`d`eable, double `p`rice, `m`obs, `v`illage gear.
    pub flags: String,
    /// Those it does not go with.
    pub not: Vec<u8>,
}
impl Enchant {
    pub fn is(&self, flag: char) -> bool {
        self.flags.contains(flag)
    }
    pub fn costs(&self, level: u8) -> std::ops::RangeInclusive<i32> {
        let at = |c: [i32; 2]| c[0] + c[1] * (level as i32 - 1);
        at(self.least)..=at(self.largest)
    }
    /// `Enchantment.getFullname`, in English as the rest of the game here.
    pub fn title(&self, level: u8) -> String {
        let name = match self.name.as_str() {
            "vanishing_curse" => "Curse of Vanishing".into(),
            "binding_curse" => "Curse of Binding".into(),
            n => title(n),
        };
        const ROMAN: [&str; 11] = ["", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
        if self.most == 1 && level == 1 { name } else { format!("{name} {}", ROMAN.get(level as usize).map_or_else(|| level.to_string(), |r| r.to_string())) }
    }
}
/// `long_name` as it is read.
pub fn title(n: &str) -> String {
    let word = |(i, w): (usize, &str)| match w {
        "of" | "the" | "a" | "and" | "on" | "with" if i > 0 => w.to_string(),
        w => w[..1].to_uppercase() + &w[1..],
    };
    n.split('_').filter(|w| !w.is_empty()).enumerate().map(word).collect::<Vec<_>>().join(" ")
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Horn {
    pub name: String,
    pub sound: String,
    pub range: f32,
    pub ticks: i32,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Painting {
    pub name: String,
    pub wide: u8,
    pub high: u8,
    /// Whether one comes by chance.
    pub usual: bool,
}
/// The game's lists of names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lists {
    pub materials: Vec<String>,
    pub trims: Vec<String>,
    pub patterns: Vec<String>,
    pub loom: Vec<u8>,
    pub sherds: Vec<String>,
    pub horns: Vec<Horn>,
    pub paintings: Vec<Painting>,
}
/// An item by its line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ware(pub HashMap<String, String>);
impl Ware {
    pub fn get(&self, k: &str) -> Option<&str> {
        self.0.get(k).map(String::as_str)
    }
    pub fn number<T: std::str::FromStr>(&self, k: &str) -> Option<T> {
        self.get(k)?.parse().ok()
    }
    pub fn list(&self, k: &str) -> Vec<&str> {
        self.get(k).into_iter().flat_map(|v| v.split(',')).filter(|v| !v.is_empty()).collect()
    }
    pub fn places(&self, k: &str) -> Vec<u8> {
        self.list(k).iter().filter_map(|v| v.parse().ok()).collect()
    }
}

/// A step of brewing: the bottle and its potion, by its place in [`potions`] and one more, before and after, and what
/// does it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brew {
    pub from: (String, u8),
    pub by: Vec<String>,
    pub to: (String, u8),
}
/// A step at the smithing table.
#[derive(Clone, Debug, PartialEq)]
pub struct Forge {
    pub template: String,
    pub base: Vec<String>,
    pub addition: Vec<String>,
    /// The thing it becomes, or the pattern that is laid on it.
    pub makes: Result<String, u8>,
}
#[derive(Default)]
pub struct Book {
    pub brews: Vec<Brew>,
    pub forges: Vec<Forge>,
    /// What becomes something else with all it has: shulker boxes and bundles that are dyed.
    pub turns: Vec<(Vec<String>, Vec<String>, String)>,
    /// What takes any dye.
    pub dyed: Vec<String>,
    pub enchants: Vec<Enchant>,
    pub lists: Lists,
    pub items: HashMap<String, Ware>,
}
pub fn read(text: &str) -> Book {
    let mut b = Book::default();
    let mut not: Vec<Vec<String>> = Vec::new();
    let mut loom: Vec<String> = Vec::new();
    for line in text.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| w.get(i).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
        let s = |i: usize| w.get(i).unwrap_or(&"").to_string();
        match w[0] {
            "e" => {
                b.enchants.push(Enchant { name: s(1), most: n(2) as u8, weight: n(3), least: [n(4), n(5)], largest: [n(6), n(7)], anvil: n(8), flags: s(9), not: Vec::new() });
                not.push(s(10).split(',').map(String::from).collect());
            }
            "l" => {
                let all: Vec<String> = w[2..].iter().map(|v| v.to_string()).collect();
                match w[1] {
                    "materials" => b.lists.materials = all,
                    "trims" => b.lists.trims = all,
                    "patterns" => b.lists.patterns = all,
                    "sherds" => b.lists.sherds = all,
                    _ => loom = all,
                }
            }
            "b" => {
                let potion = |s: &str| if s == "-" { 0 } else { potion(s) };
                b.brews.push(Brew { from: (s(1), potion(w[2])), by: s(3).split(',').map(String::from).collect(), to: (s(4), potion(w[5])) });
            }
            "g" => {
                let many = |i: usize| s(i).split(',').map(String::from).collect();
                let makes = match w[4].strip_prefix('!') {
                    Some(p) => Err(b.lists.trims.iter().position(|t| t == p).unwrap_or(0) as u8),
                    None => Ok(s(4)),
                };
                b.forges.push(Forge { template: s(1), base: many(2), addition: many(3), makes });
            }
            "u" => b.turns.push((s(1).split(',').map(String::from).collect(), s(2).split(',').map(String::from).collect(), s(3))),
            "v" => b.dyed.extend(s(1).split(',').map(String::from)),
            "h" => b.lists.horns.push(Horn { name: s(1), sound: s(2), range: n(3) as f32, ticks: n(4) }),
            "p" => b.lists.paintings.push(Painting { name: s(1), wide: n(2) as u8, high: n(3) as u8, usual: n(4) > 0 }),
            "i" => {
                b.items.insert(s(1), Ware(w[2..].iter().filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect()));
            }
            _ => {}
        }
    }
    for (e, not) in not.iter().enumerate() {
        b.enchants[e].not = not.iter().filter_map(|n| b.enchants.iter().position(|o| o.name == *n)).map(|i| i as u8).collect();
    }
    b.lists.loom = loom.iter().filter_map(|n| b.lists.patterns.iter().position(|p| p == n)).map(|i| i as u8).collect();
    b
}
pub fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(|| crate::pack::pack().map(|p| read(&p.wares)).unwrap_or_default())
}
pub fn enchants() -> &'static [Enchant] {
    &book().enchants
}
pub fn lists() -> &'static Lists {
    &book().lists
}
pub fn enchant(name: &str) -> Option<u8> {
    enchants().iter().position(|e| e.name == name).map(|i| i as u8)
}
pub fn effects() -> &'static [EffectDef] {
    EFFECTS
}
pub fn effect(name: &str) -> Option<u8> {
    EFFECTS.iter().position(|e| e.id == name).map(|i| i as u8)
}
pub fn potions() -> &'static [PotionDef] {
    POTIONS
}
/// What a potion is called, stronger and longer ones like the rest; nothing for none.
pub fn potion_name(p: u8) -> &'static str {
    (p as usize).checked_sub(1).and_then(|i| POTIONS.get(i)).map_or("", |p| p.name)
}
/// 1 and the place of a potion, 0 for none.
pub fn potion(name: &str) -> u8 {
    POTIONS.iter().position(|p| p.id == name).map_or(0, |i| i as u8 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_lines_are_read_and_the_names_found_again() {
        let b = read("e mending 1 2 25 25 75 25 4 -rld infinity\ne infinity 1 1 20 0 50 0 8 -tld mending\nl patterns base creeper\nl loom creeper\nh sing_goat_horn item.goat_horn.sound.1 256 140\ni bow m=1 d=384 n=0,1 x=string\n");
        assert_eq!((b.enchants[0].not.as_slice(), b.enchants[1].not.as_slice()), ([1].as_slice(), [0].as_slice()));
        assert_eq!((b.enchants[0].costs(1), b.enchants[0].is('t'), b.enchants[1].is('t')), (25..=75, false, true));
        assert_eq!((b.lists.loom.as_slice(), b.lists.horns[0].ticks), ([1].as_slice(), 140));
        assert_eq!((b.items["bow"].number::<u16>("d"), b.items["bow"].places("n")), (Some(384), vec![0, 1]));
        assert_eq!((title("bane_of_arthropods"), b.enchants[0].title(1)), ("Bane of Arthropods".into(), "Mending".into()));
    }
}
