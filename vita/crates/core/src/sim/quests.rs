//! What the simulation wants to know of land that is not there yet: where the nearest structure of a kind stands. That
//! takes long, so whoever makes the land looks for it, and the answer comes some ticks later (`findNearestMapStructure`).
use super::maps::Map;
use super::*;
use crate::blocks::point;
use crate::loot::Chart;

/// Someone asks: which structures, from where, and how many of their own cells away at most.
#[derive(Clone, Debug, PartialEq)]
pub struct Quest {
    pub what: Vec<String>,
    pub from: [i32; 3],
    pub radius: i32,
    /// Chunks of such as are on a map already and do not count.
    pub known: Vec<[i32; 2]>,
    /// The scale of the map that is to show it, if one is: then the answer tells where water is around it.
    pub scale: Option<u8>,
    goal: Goal,
}
#[derive(Clone, Debug, PartialEq)]
enum Goal {
    /// An eye of ender flies that way.
    Eye(Stack),
    /// The map of this number shows it, with such a mark.
    Map(u32, String),
}
/// Where it stands, and by places of the map whether water is there.
pub type Answer = Option<([i32; 3], Vec<bool>)>;

impl Sim {
    /// A map to a structure: its number, for the thing that shows it. The land around is drawn when the answer comes.
    pub(super) fn chart_to(&mut self, c: &Chart, from: [i32; 3]) -> u32 {
        let id = self.maps.keys().last().map_or(0, |k| k + 1);
        self.maps.insert(id, Map::new([from[0], from[2]], c.zoom));
        let known = if c.fresh { self.maps.values().filter_map(|m| m.target).map(|t| t.map(|v| v >> 4)).collect() } else { Vec::new() };
        self.quests.push_back(Quest { what: c.to.clone(), from, radius: c.radius as i32, known, scale: Some(c.zoom), goal: Goal::Map(id, c.kind.clone()) });
        id
    }
    /// `EnderEyeItem.use`.
    pub(super) fn throw_eye(&mut self, land: &dyn Land, held: Stack) -> bool {
        let dir = math::forward(self.player.yaw, self.player.pitch).map(f64::from);
        if let Some(h) = point(land.world(), self.eye(), dir, REACH, false)
            && land.info(h.at[0], h.at[1], h.at[2]).is_some_and(|i| i.block == "end_portal_frame")
        {
            return false;
        }
        // One at a time: the search for the first is still on.
        if self.quests.iter().any(|q| matches!(q.goal, Goal::Eye(_))) || self.asked > 0 {
            return true;
        }
        let from = self.player.pos.map(|v| v.floor() as i32);
        self.quests.push_back(Quest { what: vec!["stronghold".into()], from, radius: 100, known: Vec::new(), scale: None, goal: Goal::Eye(Stack { count: 1, ..held }) });
        self.asked = 200;
        true
    }
    /// The answer to a quest.
    pub fn resolve(&mut self, q: Quest, a: Answer) {
        match (q.goal, a) {
            (Goal::Eye(what), Some((to, _))) => {
                self.asked = 0;
                // It leaves the hand only now that it is sure to fly.
                let mut hand = self.inventory.hand();
                if hand.item == what.item && self.survival {
                    hand.take(1);
                    let i = self.inventory.held;
                    self.inventory.slots[i] = hand;
                }
                let at = self.player.pos;
                let from = [at[0], at[1] + self.player.height() as f64 / 2.0, at[2]];
                let d = [to[0] as f64 - from[0], to[2] as f64 - from[2]];
                let far = d[0].hypot(d[1]);
                let goal = if far > 12.0 { [from[0] + d[0] / far * 12.0, from[1] + 8.0, from[2] + d[1] / far * 12.0] } else { to.map(f64::from) };
                let pitch = 0.33 + self.random.float() * 0.17;
                self.say("entity.ender_eye.launch", at, 1.0, pitch);
                let survives = self.random.int(5) > 0;
                self.arrows.push(Arrow { at: from, last: from, own: true, shot: Shot::Eye, what, goal, full: survives, ..Default::default() });
            }
            (Goal::Eye(_), None) => self.asked = 0,
            (Goal::Map(id, kind), Some((to, wet))) => {
                if let Some(m) = self.maps.get_mut(&id) {
                    m.show(to, &kind, &wet);
                }
            }
            (Goal::Map(id, _), None) => {
                // There is none near: he does not sell such a map, and one that lies in a chest shows nothing.
                self.maps.remove(&id);
                for m in self.mobs.iter_mut() {
                    if let Some(d) = &mut m.deals {
                        d.offers.retain(|o| o.gives.more.get().map != id + 1);
                    }
                }
                let plain = |s: &mut Stack| if s.more.get().map == id + 1 { *s = s.with(|e| e.map = 0) };
                self.stores.values_mut().flat_map(|s| &mut s.items).chain(&mut self.inventory.slots).for_each(plain);
            }
        }
    }
    /// Maps among what someone offers get their numbers.
    pub(super) fn chart_offers(&mut self) {
        let Some(p) = crate::pack::pack() else { return };
        for i in 0..self.mobs.len() {
            let at = self.mobs[i].at.map(|v| v.floor() as i32);
            let Some(mut d) = self.mobs[i].deals.take() else { continue };
            for o in d.offers.iter_mut().filter(|o| o.gives.name().ends_with("_map") && o.gives.more.get().map == 0) {
                let name = o.gives.name();
                let chart = p.bargains.iter().filter(|b| b.gives.0 == name).flat_map(|b| &b.changes).find_map(|c| if let crate::loot::Change::Chart(c) = &c.1 { Some(c) } else { None });
                if let Some(c) = chart {
                    let id = self.chart_to(c, at);
                    o.gives = o.gives.with(|e| e.map = id + 1);
                }
            }
            self.mobs[i].deals = Some(d);
        }
    }
}
impl Map {
    /// `MapItem.renderBiomePreviewMap` and `MapItemSavedData.addTargetDecoration`.
    fn show(&mut self, to: [i32; 3], kind: &str, wet: &[bool]) {
        self.center = middle_of([to[0] as f64, to[2] as f64], self.scale);
        self.target = Some([to[0], to[2]]);
        let place = |rgb: u32| crate::pack::pack().and_then(|p| p.colors.iter().position(|c| *c == rgb)).unwrap_or(0) as u8 * 4;
        let (orange, brown) = (place(0xd87f33), place(0x664c33));
        let water = |x: i32, z: i32| wet.get((z * 128 + x) as usize).copied().unwrap_or(false);
        for (x, z) in (1..127).flat_map(|x| (1..127).map(move |z| (x, z))) {
            let n = (-1..2).flat_map(|dx| (-1..2).map(move |dz| (dx, dz))).filter(|d| *d != (0, 0) && water(x + d.0, z + d.1)).count();
            // Shades: 0 low, 1 normal, 2 high, 3 lowest.
            let c = match (water(x, z), n) {
                (true, 8) if z % 2 == 0 => orange + match (x + ((z as f32).sin() * 7.0) as i32) / 8 % 5 { 0 | 4 => 0, 1 | 3 => 1, 2 => 2, _ => 3 },
                (true, 8) => 0,
                (true, 6..) => orange + 1,
                (true, 2..) => orange,
                (true, _) => orange + 3,
                (false, 0) => 0,
                (false, 4..) => brown + 1,
                (false, _) => brown + 3,
            };
            self.colors[(z * 128 + x) as usize] = c;
        }
        let [x, z] = self.spot(to[0] as f64, to[2] as f64);
        self.marks.push(maps::Mark { kind: kind.into(), at: [(x * 2.0) as i8, (z * 2.0) as i8], turn: 8, name: String::new() });
        self.changes += 1;
    }
}
/// `MapItemSavedData.createFresh`: maps lie side by side.
pub(super) fn middle_of(at: [f64; 2], scale: u8) -> [i32; 2] {
    let size = 128 << scale;
    at.map(|v| ((v + 64.0) / size as f64).floor() as i32 * size + size / 2 - 64)
}
/// The places in the world of a map's 128 by 128, in quarters of four blocks, around such a target.
pub fn places(to: [i32; 3], scale: u8) -> impl Iterator<Item = [i32; 3]> {
    let k = 1 << scale;
    let c = middle_of([to[0] as f64, to[2] as f64], scale);
    (0..128 * 128).map(move |i| [(c[0] / k - 64 + i % 128) * k >> 2, 63 >> 2, (c[1] / k - 64 + i / 128) * k >> 2])
}
