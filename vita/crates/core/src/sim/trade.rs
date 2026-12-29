//! Trading: `Villager.mobInteract`, `WanderingTrader.mobInteract` and what comes of a trade.
use super::*;
use crate::deals::TRADER;
use crate::window::Kind;

/// The number of someone's trade in the tables; `None` for those that have none to speak of.
pub(super) fn trade_of(m: &Mob) -> Option<u8> {
    match m.species {
        Species::WanderingTrader => Some(TRADER),
        // Neither those without a trade nor nitwits.
        Species::Villager => Some(m.second).filter(|t| !matches!(t, 0 | 11)),
        _ => None,
    }
}

impl Sim {
    /// With whom the player trades, and that he is still there.
    pub(super) fn trade(&mut self) {
        self.close_sales();
        let with = match self.window.as_ref().map(|w| w.kind) {
            Some(Kind::Trade(id)) => Some(id),
            _ => None,
        };
        let me = self.player.pos;
        let mut there = false;
        for m in self.mobs.iter_mut().filter(|m| m.deals.is_some()) {
            let who = trade_of(m).unwrap_or(0);
            m.busy = Some(m.id) == with && m.alive() && distance2(m.at, me) < 64.0 && m.hurt == 0;
            there |= m.busy;
            if m.busy {
                continue;
            }
            let look = m.look;
            if let Some(d) = &mut m.deals
                && d.tick(&self.book.market, who, look, &mut self.random)
            {
                // `Regeneration` for ten seconds.
                m.health = (m.health + 4.0).min(m.most);
                let at = [m.at[0], m.at[1] + 1.0, m.at[2]];
                self.sprung.push(at);
            }
        }
        self.chart_offers();
        for at in std::mem::take(&mut self.sprung) {
            self.dust(Bit::Happy, at, 0.6, 8);
        }
        if with.is_some() && !there {
            self.shut();
        }
        let trust = with.and_then(|id| self.mobs.iter().find(|m| m.id == id)).and_then(|m| m.deals.as_ref().map(|d| (d.trust - m.count[5].max(0), d.offers.clone())));
        if let (Some(w), Some((trust, offers))) = (&mut self.window, trust) {
            (w.trust, w.offers) = (trust, offers);
        }
    }
    /// What was traded since the last tick comes home to him: `Villager.rewardTradeXp`, `notifyTrade`.
    pub(super) fn close_sales(&mut self) {
        let Some(w) = self.window.as_mut().filter(|w| !w.sold.is_empty()) else { return };
        let Kind::Trade(id) = w.kind else { return };
        let sold = std::mem::take(&mut w.sold);
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) else { return };
        let (at, learns) = ([m.at[0], m.at[1] + 0.5, m.at[2]], m.species == Species::Villager);
        let Some(d) = &mut m.deals else { return };
        let mut worth = 0;
        for i in sold {
            let Some(o) = d.offers.get_mut(i) else { continue };
            o.used = o.used.saturating_add(1);
            worth += 3 + self.random.int(4);
            if learns {
                d.worth += o.worth as i32;
                d.trust = (d.trust + 2).min(25);
                if d.rises() && d.rise == 0 {
                    d.rise = 40;
                    worth += 5;
                }
            }
        }
        let high = self.random.triangle() * 0.2 + 1.0;
        self.say(if learns { "entity.villager.yes" } else { "entity.wandering_trader.yes" }, at, 1.0, high);
        self.reward(worth, at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;
    use crate::deals::{Deal, Market, Offer};
    use crate::window::{Press, Slot};

    #[test]
    fn stone_is_sold_for_planks_until_he_has_no_more() {
        let mut w = Field::new();
        let mut s = Sim::new([0.5, 64.0, 0.5], 0.0);
        (s.survival, s.wild) = (true, false);
        let (stone, planks) = (w.blocks.item("stone").unwrap(), w.blocks.item("oak_planks").unwrap());
        let offer = Offer { wants: Stack::new(stone, 10), gives: Stack::new(planks, 2), most: 3, worth: 4, discount: 0.05, ..Default::default() };
        s.book.market = Market { deals: vec![Deal { who: 5, level: 1, homes: 0, offer, how: usize::MAX }, Deal { who: 5, level: 2, homes: 0, offer, how: usize::MAX }], counts: vec![(5, 1, 2), (5, 2, 1)] };
        let id = s.birth(Species::Villager, [0.5, 64.0, 2.5], false);
        // One without a workplace that has sold nothing yet has no trade.
        w.put([1, 64, 3], "composter[level=0]");
        (s.mobs[0].second, s.mobs[0].mark) = (5, Some([1, 64, 3]));
        s.inventory.slots[4] = Stack::new(stone, 64);
        s.tick(&mut w, &Input::default(), &Act { use_: true, use_now: true, ..Default::default() });
        assert_eq!(s.window.as_ref().map(|w| w.kind), Some(Kind::Trade(id)));
        s.tick(&mut w, &Input::default(), &Act::default());
        let mut open = s.window.take().unwrap();
        for slot in [Slot::Offer(0), Slot::Made] {
            open.press(slot, Press::Quick, &mut s.inventory, &mut s.stores, &s.book, &w.blocks);
        }
        // Three times ten, and no more: he has to work first.
        assert_eq!((s.inventory.count(planks), open.grid[0].count, open.made.empty()), (6, 34, true));
        s.window = Some(open);
        s.tick(&mut w, &Input::default(), &Act::default());
        s.shut();
        let d = s.mobs[0].deals.clone().unwrap();
        assert_eq!((d.worth, d.trust, d.offers[0].used, s.inventory.count(stone)), (12, 6, 3, 34));
        for _ in 0..50 {
            s.tick(&mut w, &Input::default(), &Act::default());
        }
        let line = wild::mob_line(&s.mobs[0], &w.blocks);
        assert_eq!((s.mobs[0].deals.as_ref().unwrap().level, s.mobs[0].deals.as_ref().unwrap().offers.len()), (2, 2));
        s.take_mob(&w.blocks, &line).unwrap();
        assert_eq!(s.mobs[1].deals.as_ref().unwrap().offers, s.mobs[0].deals.as_ref().unwrap().offers);
    }
}
