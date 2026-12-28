//! Trades with villagers and the wandering trader: what each may offer, from the game's tables, and what one of them
//! has come to offer (`VillagerTrade`, `MerchantOffer`, `Villager`).
use crate::blocks::Blocks;
use crate::extra::{self, More};
use crate::items::{Stack, by_name, most, name};
use crate::loot;
use crate::random::Random;

/// Who the wandering trader is among the trades, `looks::TRADES`.
pub const TRADER: u8 = 100;
/// The experience at which one comes to the next level.
const LEVELS: [i32; 6] = [0, 10, 70, 150, 250, i32::MAX];

/// One line of the game's tables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deal {
    pub who: u8,
    pub level: u8,
    /// Which regions' villagers have it, a bit each; none: all.
    pub homes: u8,
    pub offer: Offer,
    /// Its place among the pack's bargains, for what is done to the thing before he offers it.
    pub how: usize,
}
/// What one asks and gives.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Offer {
    pub wants: Stack,
    pub also: Stack,
    pub gives: Stack,
    pub used: u8,
    /// How often he does it until he has worked again.
    pub most: u8,
    /// His experience from it.
    pub worth: u8,
    pub discount: f32,
    pub demand: i32,
}
impl Offer {
    /// `MerchantOffer.getModifiedCostCount`: what is much bought becomes dearer, and friends pay less.
    pub fn price(&self, trust: i32) -> u8 {
        let base = self.wants.count as i32;
        let dearer = ((base * self.demand) as f32 * self.discount).floor().max(0.0) as i32;
        let less = (trust as f32 * self.discount).floor() as i32;
        (base + dearer - less).clamp(1, most(self.wants.item) as i32) as u8
    }
    /// `VillagerTrade.getOffer`: what he gives is enchanted or filled, and costs more for it.
    fn made(mut self, how: usize, r: &mut Random) -> Option<Self> {
        let Some(b) = crate::pack::pack().and_then(|p| p.bargains.get(how)).filter(|b| !b.changes.is_empty()) else { return Some(self) };
        let f = loot::made(&b.gives.0, b.gives.1, &b.changes, &loot::Case::default(), r);
        let mut cost = f.dear;
        if f.name == "enchanted_book" && let Some(&(e, level)) = f.extra.enchants.first() {
            let level = level as i32;
            cost = 2 + r.int(5 + level * 10) + 3 * level;
            if crate::wares::enchants()[e as usize].is('p') {
                cost *= 2;
            }
        }
        // Gear that came out without an enchantment is not offered.
        if b.changes.iter().any(|c| matches!(c.1, loot::Change::Enchant(_) | loot::Change::Levels(..))) && f.extra.enchants.is_empty() {
            return None;
        }
        self.wants.count = (b.wants.1 as i32 + cost).clamp(0, most(self.wants.item) as i32) as u8;
        self.gives = Stack { count: f.count, more: More::of(f.extra), ..self.gives };
        (self.wants.count > 0).then_some(self)
    }
    pub fn out(&self) -> bool {
        self.used >= self.most
    }
    /// `satisfiedBy`.
    pub fn met(&self, first: &Stack, second: &Stack, trust: i32) -> bool {
        first.like(&self.wants) && first.count >= self.price(trust) && if self.also.empty() { second.empty() } else { second.like(&self.also) && second.count >= self.also.count }
    }
}

/// All there is to choose from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Market {
    pub deals: Vec<Deal>,
    /// How many each has of a level: who, level, number.
    pub counts: Vec<(u8, u8, u8)>,
}
impl Market {
    pub fn new(blocks: &Blocks) -> Self {
        let Some(p) = crate::pack::pack() else { return Self::default() };
        let stack = |s: &(String, u8)| {
            let plain = Stack::new(by_name(blocks, &s.0)?, s.1);
            // What is asked for in a bottle is water.
            Some(if s.0 == "potion" { plain.with(|e| e.potion = crate::wares::potion("water")) } else { plain })
        };
        let deals = p.bargains.iter().enumerate().filter_map(|(how, b)| {
            let also = match &b.also {
                Some(a) => stack(a)?,
                None => Stack::default(),
            };
            let offer = Offer { wants: stack(&b.wants)?, also, gives: stack(&b.gives)?, used: 0, most: b.uses, worth: b.worth, discount: b.discount, demand: 0 };
            Some(Deal { who: b.who, level: b.level, homes: b.homes, offer, how })
        });
        Self { deals: deals.collect(), counts: p.counts.clone() }
    }
}

/// What a villager has to offer, and how well he knows his trade.
#[derive(Clone, Debug, PartialEq)]
pub struct Deals {
    pub level: u8,
    pub worth: i32,
    pub offers: Vec<Offer>,
    /// What trading with him has won one: up to 25.
    pub trust: i32,
    /// How often he has restocked today, and when he last did.
    rests: u8,
    last: i32,
    /// Ticks until he comes to the next level.
    pub rise: i32,
}
impl Deals {
    pub fn new(market: &Market, who: u8, home: u8, r: &mut Random) -> Self {
        let mut o = Self { level: 1, worth: 0, offers: Vec::new(), trust: 0, rests: 0, last: 0, rise: 0 };
        // The trader has all of his at once.
        for _ in 0..if who == TRADER { 3 } else { 1 } {
            o.fill(market, who, home, r);
            o.level += (who == TRADER) as u8;
        }
        o.level = 1;
        o
    }
    /// `AbstractVillager.addOffersFromTradeSet` for the level he is at.
    fn fill(&mut self, market: &Market, who: u8, home: u8, r: &mut Random) {
        let count = market.counts.iter().find(|c| (c.0, c.1) == (who, self.level)).map_or(0, |c| c.2);
        let mut all: Vec<&Deal> = market.deals.iter().filter(|d| (d.who, d.level) == (who, self.level) && (d.homes == 0 || d.homes >> home & 1 != 0)).collect();
        let mut left = count;
        while left > 0 && !all.is_empty() {
            let d = all.swap_remove(r.int(all.len() as i32) as usize);
            if let Some(o) = d.offer.made(d.how, r) {
                self.offers.push(o);
                left -= 1;
            }
        }
    }
    pub fn rises(&self) -> bool {
        self.level < 5 && self.worth >= LEVELS[self.level as usize]
    }
    /// How far he is to the next level, 0..1.
    pub fn part(&self) -> f32 {
        let (from, to) = (LEVELS[self.level as usize - 1], LEVELS[self.level as usize]);
        if self.level >= 5 { 1.0 } else { ((self.worth - from) as f32 / (to - from) as f32).clamp(0.0, 1.0) }
    }
    /// `Villager.customServerAiStep`: some time after the trade that did it, he comes to a new level.
    pub fn tick(&mut self, market: &Market, who: u8, home: u8, r: &mut Random) -> bool {
        self.rise = (self.rise - 1).max(0);
        let up = self.rise == 1 && self.rises();
        if up {
            self.level += 1;
            self.fill(market, who, home, r);
        }
        up
    }
    /// `Villager.restock`, at his work: twice a day at most.
    pub fn restock(&mut self, age: i32) -> bool {
        if age - self.last > 12000 {
            self.rests = 0;
        }
        let may = self.rests == 0 || self.rests < 2 && age > self.last + 2400;
        if !may || self.offers.iter().all(|o| o.used == 0) {
            return false;
        }
        for o in &mut self.offers {
            o.demand += o.used as i32 - (o.most as i32 - o.used as i32);
            o.used = 0;
        }
        (self.rests, self.last) = (self.rests + 1, age);
        true
    }

    /// A word of the saved game.
    pub fn write(&self, blocks: &Blocks) -> String {
        let thing = |s: &Stack| if s.empty() { "-,0".into() } else { format!("{},{}{}{}", name(blocks, s.item), s.count, if s.more == More::default() { "" } else { "~" }, extra::hide(&extra::text(blocks, s.more))) };
        let offers: Vec<String> = self.offers.iter().map(|o| format!("{},{},{},{},{},{},{},{}", thing(&o.wants), thing(&o.also), thing(&o.gives), o.used, o.most, o.worth, o.discount, o.demand)).collect();
        format!("{};{};{};{}", self.level, self.worth, self.trust, offers.join(";"))
    }
    pub fn read(word: &str, blocks: &Blocks) -> Option<Self> {
        let mut parts = word.split(';');
        let mut n = || parts.next()?.parse::<i32>().ok();
        let (level, worth, trust) = (n()?.clamp(1, 5) as u8, n()?, n()?);
        let offers = parts.filter(|p| !p.is_empty()).filter_map(|p| {
            // Names of blocks may have commas of their own, in brackets; those of items have none.
            let w: Vec<&str> = p.split(',').collect();
            let stack = |i: usize| match *w.get(i)? {
                "-" => Some(Stack::default()),
                n => {
                    let (count, more) = w.get(i + 1)?.split_once('~').unwrap_or((w[i + 1], ""));
                    by_name(blocks, n).zip(count.parse().ok()).map(|(i, c)| Stack { more: extra::parse(blocks, &extra::show(more)), ..Stack::new(i, c) })
                }
            };
            let small = |i: usize| w.get(i)?.parse::<u8>().ok();
            Some(Offer { wants: stack(0)?, also: stack(2)?, gives: stack(4)?, used: small(6)?, most: small(7)?, worth: small(8)?, discount: w.get(9)?.parse().ok()?, demand: w.get(10)?.parse().ok()? })
        });
        Some(Self { level, worth, trust, offers: offers.collect(), rests: 0, last: 0, rise: 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::states;

    fn market(b: &Blocks) -> Market {
        let s = |n: &str, c| Stack::new(b.item(n).unwrap(), c);
        let deal = |level, homes, gives: &str| Deal { how: usize::MAX, who: 5, level, homes, offer: Offer { wants: s("cobblestone", 20), gives: s(gives, 1), most: 4, worth: 5, discount: 0.05, ..Default::default() } };
        Market { deals: vec![deal(1, 0, "stone"), deal(1, 0, "oak_planks"), deal(1, 0b10, "dirt"), deal(2, 0, "oak_log")], counts: vec![(5, 1, 2), (5, 2, 2)] }
    }
    #[test]
    fn prices_follow_demand_and_trust_as_in_the_game() {
        let b = Blocks::new(&states());
        let mut o = market(&b).deals[0].offer;
        // 20 wheat; sold out once: demand 4, so 20 + floor(80 * 0.05).
        assert_eq!((o.price(0), o.price(25)), (20, 19));
        o.demand = 4;
        assert_eq!(o.price(0), 24);
        o.demand = -8;
        assert_eq!(o.price(-100), 25);
    }
    #[test]
    fn a_villager_sells_out_restocks_and_rises() {
        let b = Blocks::new(&states());
        let (m, mut r) = (market(&b), Random::new(3));
        let mut d = Deals::new(&m, 5, 0, &mut r);
        // Never the one of another region.
        assert!(d.offers.len() == 2 && d.offers.iter().all(|o| b.get(o.gives.item).block != "dirt"));
        d.offers[0].used = 4;
        assert!(d.offers[0].out() && d.restock(100) && !d.offers[0].out());
        assert_eq!([d.offers[0].demand, d.offers[1].demand], [4, -4]);
        d.offers[0].used = 1;
        assert!(!d.restock(200) && d.restock(2600));
        d.offers[0].used = 1;
        assert!(!d.restock(6000) && d.restock(15000));
        (d.worth, d.rise) = (10, 40);
        assert_eq!((0..50).filter(|_| d.tick(&m, 5, 0, &mut r)).count(), 1);
        assert_eq!((d.level, d.offers.len()), (2, 3));
        let back = Deals::read(&d.write(&b), &b).unwrap();
        assert_eq!((back.level, back.worth, back.offers), (2, 10, d.offers));
    }
}
