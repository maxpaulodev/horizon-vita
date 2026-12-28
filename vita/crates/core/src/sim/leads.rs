//! Leads: who is on one, who holds it, and the knots on fences (`Leashable`, `LeadItem`, `LeashFenceKnotEntity`).
use super::craft::Make;
use super::*;
use crate::mobs::flag;

/// What the other end of a lead is tied to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tie {
    Player,
    /// A knot on a fence.
    Post([i32; 3]),
    /// Another mob: a trader's llamas to him.
    Mob(u32),
}
/// As a word for the saved game, and back.
pub fn word(t: Option<Tie>) -> String {
    match t {
        None => "-".into(),
        Some(Tie::Player) => "me".into(),
        Some(Tie::Post(p)) => format!("{}/{}/{}", p[0], p[1], p[2]),
        Some(Tie::Mob(id)) => id.to_string(),
    }
}
pub fn tie_of(s: &str) -> Option<Tie> {
    if s == "me" {
        return Some(Tie::Player);
    }
    if let Ok(p) = <[i32; 3]>::try_from(s.split('/').filter_map(|v| v.parse().ok()).collect::<Vec<_>>()) {
        return Some(Tie::Post(p));
    }
    s.parse().ok().map(Tie::Mob)
}
/// How far a lead reaches before it pulls, and before it breaks.
const SLACK: f64 = 6.0;
const SNAP: f64 = 12.0;

/// `Mob.canBeLeashed`: animals, golems, allays and the like, but no monsters and no villagers.
pub fn led(m: &Mob) -> bool {
    use Species as S;
    let s = m.species;
    !matches!(s, S::Villager | S::WanderingTrader | S::Bat | S::Turtle | S::Cod | S::Salmon | S::Pufferfish | S::TropicalFish | S::Tadpole) && (!m.hostile() || matches!(s, S::ZombieHorse | S::ZombieNautilus))
}

impl Sim {
    /// Where the other end of a lead is.
    pub fn tied_to(&self, t: Tie) -> Option<[f64; 3]> {
        Some(match t {
            Tie::Player => [self.player.pos[0], self.player.pos[1] + 0.9, self.player.pos[2]],
            Tie::Post(p) => [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5],
            Tie::Mob(id) => self.mobs.iter().find(|m| m.id == id && m.alive()).map(|m| [m.at[0], m.at[1] + m.height() as f64 * 0.5, m.at[2]])?,
        })
    }
    pub(super) fn drop_lead(&mut self, at: [f64; 3]) {
        if let Some(t) = Thing::named("lead") {
            self.drop(Stack::new(t.id(), 1), at);
        }
    }
    /// Whether the player leads anybody.
    pub(super) fn leads_any(&self) -> bool {
        self.mobs.iter().any(|m| m.tie == Some(Tie::Player)) || self.crafts.iter().any(|c| c.leash == Some(Tie::Player))
    }
    /// `Mob.checkAndHandleImportantInteractions`, the part about leads.
    pub(super) fn use_lead(&mut self, id: u32, name: &str) -> bool {
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id && m.alive()) else { return false };
        let at = m.at;
        if m.tie == Some(Tie::Player) || m.tie.is_some() && name != "lead" && self.sneaking && self.inventory.hand().empty() {
            m.tie = None;
            self.say("item.lead.untied", at, 1.0, 1.0);
            if self.survival {
                self.drop_lead([at[0], at[1] + 0.5, at[2]]);
            }
            return true;
        }
        if name == "lead" && m.tie.is_none() && led(m) {
            m.tie = Some(Tie::Player);
            m.set(flag::KEEP, true);
            m.set(flag::SIT, false);
            self.say("item.lead.tied", at, 1.0, 1.0);
            self.swap("");
            return true;
        }
        false
    }
    pub(super) fn tie_craft(&mut self, _: &dyn Land, id: u32) -> bool {
        let lead = self.inventory.hand().name() == "lead";
        let Some(c) = self.crafts.iter_mut().find(|c| c.id == id && c.make() == Make::Boat) else { return false };
        let at = c.at;
        if c.leash.is_some() && (c.leash == Some(Tie::Player) || lead) {
            c.leash = None;
            self.say("item.lead.untied", at, 1.0, 1.0);
            self.drop_lead(at);
            return true;
        }
        if lead {
            c.leash = Some(Tie::Player);
            self.say("item.lead.tied", at, 1.0, 1.0);
            self.swap("");
        }
        lead
    }
    /// `LeadItem.bindPlayerMobs`: all that the player leads is tied to the fence.
    pub(super) fn tie(&mut self, _: &dyn Land, p: [i32; 3], block: &str) -> bool {
        if !(block.ends_with("_fence")) || !self.leads_any() {
            return false;
        }
        self.bind(p);
        true
    }
    fn bind(&mut self, p: [i32; 3]) {
        for m in self.mobs.iter_mut().filter(|m| m.tie == Some(Tie::Player)) {
            m.tie = Some(Tie::Post(p));
        }
        for c in self.crafts.iter_mut().filter(|c| c.leash == Some(Tie::Player)) {
            c.leash = Some(Tie::Post(p));
        }
        self.say("item.lead.tied", middle(p), 1.0, 1.0);
    }
    /// `LeashFenceKnotEntity.interact`: by hand it ties what is led, or takes up what is tied there.
    pub(super) fn use_knot(&mut self, p: [i32; 3]) -> bool {
        if self.leads_any() {
            self.bind(p);
            return true;
        }
        let mut any = false;
        for m in self.mobs.iter_mut().filter(|m| m.tie == Some(Tie::Post(p))) {
            (m.tie, any) = (Some(Tie::Player), true);
        }
        for c in self.crafts.iter_mut().filter(|c| c.leash == Some(Tie::Post(p))) {
            (c.leash, any) = (Some(Tie::Player), true);
        }
        if any {
            self.say("item.lead.untied", middle(p), 1.0, 1.0);
        }
        any
    }
    /// All fences with a knot.
    pub fn knots(&self) -> Vec<[i32; 3]> {
        let all = self.mobs.iter().map(|m| m.tie).chain(self.crafts.iter().map(|c| c.leash));
        let mut l: Vec<[i32; 3]> = all.filter_map(|t| if let Some(Tie::Post(p)) = t { Some(p) } else { None }).collect();
        l.sort_unstable();
        l.dedup();
        l
    }
    /// `Leashable.tickLeash` for all mobs, before they move.
    pub(super) fn lead_on(&mut self, land: &dyn Land) {
        for i in 0..self.mobs.len() {
            let Some(t) = self.mobs[i].tie else { continue };
            let post = if let Tie::Post(p) = t { Some(p) } else { None };
            // A fence that is gone lets go.
            let gone = post.is_some_and(|p| land.info(p[0], p[1], p[2]).is_some_and(|i| !i.block.ends_with("_fence")));
            let to = self.tied_to(t).filter(|_| !gone && !(t == Tie::Player && self.dead()));
            let m = &mut self.mobs[i];
            let mine = [m.at[0], m.at[1] + m.height() as f64 * 0.5, m.at[2]];
            let far = to.map_or(f64::INFINITY, |to| distance2(to, mine).sqrt());
            if to.is_none() && !gone && matches!(t, Tie::Mob(_)) || far > SNAP || !m.alive() {
                m.tie = None;
                m.set(flag::HELD, false);
                let at = m.at;
                self.say("item.lead.break", at, 1.0, 1.0);
                if !matches!(t, Tie::Mob(_)) {
                    self.drop_lead(at);
                }
                continue;
            }
            let to = to.expect("just looked at");
            m.held_at = Some([to[0], to[1] - 0.9, to[2]]);
            if far > SLACK - 0.6 - m.width() as f64 {
                // `checkElasticInteractions`: a spring that is only felt once it is taut.
                let k = (far - SLACK).max(0.0) / far;
                let d: [f64; 3] = std::array::from_fn(|i| (to[i] - mine[i]) * k);
                let along: f64 = (0..3).map(|i| d[i] * m.velocity[i] as f64).sum();
                let part = if along >= 0.0 { 0.3 } else { 1.0 };
                let elastic = [0.8, 0.2, 0.8];
                let own = if t == Tie::Player { self.player.velocity } else { [0.0; 3] };
                for i in 0..3 {
                    m.velocity[i] += (d[i] * part * elastic[i]) as f32 + if k > 0.0 { (own[i] - m.velocity[i]) * 0.11 } else { 0.0 };
                }
                if m.velocity[1] > -0.5 {
                    m.fall = m.fall.min(1.0);
                }
                m.pulled = true;
            }
        }
        for m in self.mobs.iter_mut().filter(|m| m.tie.is_none()) {
            m.held_at = None;
        }
    }
    /// The same for a boat.
    pub(super) fn tug_craft(&mut self, c: &mut Craft, t: Tie) {
        let Some(to) = self.tied_to(t) else {
            c.leash = None;
            return;
        };
        let from = [c.at[0], c.at[1] + 0.5, c.at[2]];
        let far = distance2(to, from).sqrt();
        if far > SNAP {
            c.leash = None;
            self.say("item.lead.break", c.at, 1.0, 1.0);
            self.drop_lead(c.at);
        } else if far > SLACK {
            let k = (far - SLACK) / far;
            let elastic = [0.8, 0.2, 0.8];
            for i in 0..3 {
                let d = (to[i] - from[i]) * k;
                c.velocity[i] += d * elastic[i] * if d * c.velocity[i] >= 0.0 { 0.3 } else { 1.0 };
            }
            let want = (to[2] - from[2]).atan2(to[0] - from[0]) as f32 - std::f32::consts::FRAC_PI_2;
            c.yaw += super::craft::wrap(want - c.yaw) * 0.1;
        }
    }
}
