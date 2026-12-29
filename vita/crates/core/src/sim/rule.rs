//! The land by the game's own rules (`crate::rules`), where its files are there: every change to a block goes through
//! them, and what they say happens besides is carried out here.
use super::*;
use crate::rules::{AWAKE, Level, Rules, at, here, side};
use horizon_core::geometry::{BlockHit, Vec3 as Point};
use horizon_core::position::ChunkPos;
use horizon_core::random::LegacyRandom;
use horizon_core::ticks::{ChunkTicks, SavedTick, TickPriority, TickTypeId};
use horizon_world::fluid::FluidKind;
use horizon_world::level::{InteractionResult, LevelEvent, PlaceContext, PlaceOutcome, PlacementSource, PlayerContext, PlayerEffect, Ticks, flags};
use horizon_world::registry::BlockStateId;
use std::collections::HashMap;
use std::sync::Arc;

/// Columns around the player in which things grow and wither.
const GROWING: i32 = 4;

/// What the rules keep between one tick and the next.
pub(super) struct Course {
    ticks: Ticks,
    dice: LegacyRandom,
    /// Columns whose ticks are counted.
    awake: HashMap<(i32, i32), ()>,
    /// The ticks of those left behind.
    asleep: HashMap<(i32, i32), (Option<ChunkTicks>, Option<ChunkTicks>)>,
    /// Ticks of a saved game, until their columns are there.
    saved: Vec<(bool, SavedTick)>,
    /// How many springs of lava new land has had.
    springs: i32,
}
impl Course {
    pub fn new(seed: i64) -> Self {
        Self { ticks: Ticks::new(seed as i32), dice: LegacyRandom::new(seed), awake: HashMap::new(), asleep: HashMap::new(), saved: Vec::new(), springs: 0 }
    }
}

/// Names of sounds that came from the rules, each kept once.
fn lasting(name: &str) -> &'static str {
    static KNOWN: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = known.iter().find(|k| **k == name) {
        return k;
    }
    let new: &'static str = Box::leak(name.to_string().into_boxed_str());
    known.push(new);
    new
}

impl Sim {
    /// Whether the game's own rules are there. Without them the land follows the simpler ones of `place` and `fluids`.
    pub fn ruled(&self) -> bool {
        self.rules.is_some()
    }
    /// Has the rules do something to the land, then lets happen what comes of it.
    pub(super) fn act<R>(&mut self, land: &mut dyn Land, f: impl FnOnce(&Rules, &mut Level, &mut Ticks) -> R) -> Option<R> {
        let rules = self.rules.clone()?;
        let time = self.time as f32;
        let p = &self.player;
        let r = WIDTH as f64 / 2.0;
        let me = [p.pos[0] - r, p.pos[1], p.pos[2] - r, p.pos[0] + r, p.pos[1] + p.height() as f64, p.pos[2] + r];
        let mut level = Level {
            land,
            dice: &mut self.course.dice,
            stores: &mut self.stores,
            mobs: &self.mobs,
            me: (self.health > 0.0).then_some(me),
            lying: &self.drops,
            arrows: &self.arrows,
            middle: (p.pos[0].floor() as i32 >> 4, p.pos[2].floor() as i32 >> 4),
            fittings: &self.fittings,
            carts: &self.crafts,
            time: self.ticks as i64,
            dark: clock::darkness(time, self.weather.light()) as i32,
            sun: clock::angle(time),
            raining: self.weather.rain > 0.2,
            thundering: self.weather.rain * self.weather.thunder > 0.9,
            seed: self.seed,
            events: Vec::new(),
            changed: Vec::new(),
            spilled: Vec::new(),
        };
        let out = f(&rules, &mut level, &mut self.course.ticks);
        let (events, changed, spilled) = (std::mem::take(&mut level.events), std::mem::take(&mut level.changed), std::mem::take(&mut level.spilled));
        let mut boxes = Vec::new();
        for (p, old, new) in changed {
            self.sites.changed(land.blocks(), p, new);
            let (was, is) = (land.blocks().get(old).block, land.blocks().get(new).block);
            if was != is && !(was.ends_with("anvil") && is.ends_with("anvil")) {
                if was.ends_with("shulker_box") {
                    boxes.push(p);
                }
                if self.fittings.contains_key(&p) || was.ends_with("lightning_rod") {
                    self.clear_out(p, was);
                }
                if matches!(was, "beehive" | "bee_nest") && let Some(h) = self.hives.get(&p) {
                    self.unhived = Some((p, [h.bees, h.honey]));
                }
                if is.ends_with("lightning_rod") {
                    self.rods.insert(p);
                }
            }
            if land.blocks().get(new).block == "hopper" {
                self.hoppers.insert(p);
            }
            // One that nobody had opened gives what is in it now.
            if land.blocks().get(old).kind == Kind::Chest && land.blocks().get(old).block != land.blocks().get(new).block && !self.stores.contains_key(&p) {
                self.unlock(land, p);
                if let Some(s) = self.stores.remove(&p) {
                    s.items.into_iter().for_each(|s| self.spill(s, p));
                }
            }
        }
        for (p, s) in spilled {
            // A shulker box keeps what is in it.
            if boxes.contains(&p) {
                self.boxed = Some((p, s.items.into_iter().enumerate().filter(|s| !s.1.empty()).map(|(i, s)| (i as u8, s)).collect()));
                continue;
            }
            s.items.into_iter().for_each(|s| self.spill(s, p));
        }
        for e in events {
            self.happen(land, e);
        }
        Some(out)
    }

    /// Sets a block with all that follows from it.
    pub(super) fn set(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) -> bool {
        self.act(land, |r, l, t| r.blocks.set_block(l, t, at(p), BlockStateId(id as u32), flags::UPDATE_ALL)).unwrap_or(false)
    }

    /// Puts a block item down where the pointer is.
    pub(super) fn lay(&mut self, land: &mut dyn Land, name: &str, h: &Hit) -> Option<[i32; 3]> {
        let p = &self.player;
        let source = PlacementSource::Player { yaw: yaw(p.yaw), pitch: p.pitch.to_degrees(), sneaking: self.sneaking };
        let how = PlaceContext { clicked_pos: at(h.at), face: side(h.face), hit: Point::new(h.point[0], h.point[1], h.point[2]), inside: false, source, item: format!("minecraft:{name}"), can_use_game_master_blocks: false };
        match self.act(land, |r, l, t| r.blocks.place_block(l, t, &how))? {
            PlaceOutcome::Placed { pos, .. } => Some(here(pos)),
            _ => None,
        }
    }
    /// Uses a block, with what is in the hand first and then without it. Whether it answered, and whether the arm
    /// swings.
    pub(super) fn click(&mut self, land: &mut dyn Land, h: &Hit, held: &str) -> InteractionResult {
        let hit = BlockHit { block: at(h.at), direction: side(h.face), location: Point::new(h.point[0], h.point[1], h.point[2]), inside: false };
        let p = &self.player;
        let who = PlayerContext { yaw: yaw(p.yaw), pitch: p.pitch.to_degrees(), may_build: true, can_eat: !self.survival || self.needs.food < 20, game_master: false, respawn_point: None };
        let held = (!held.is_empty()).then(|| format!("minecraft:{held}"));
        self.act(land, |r, l, t| r.blocks.use_item_on(l, t, hit, who, held.as_deref())).unwrap_or(InteractionResult::Pass)
    }

    /// `ServerLevel.tick`, the part about blocks.
    pub(super) fn rule(&mut self, land: &mut dyn Land) {
        self.rouse_columns(land);
        self.act(land, |r, l, t| {
            t.begin_handling_tick();
            r.blocks.tick_scheduled(l, t);
            let (x, z) = l.middle;
            let floor = l.land.heights().0;
            // `ServerLevel.tickChunk`: three places in each section that has anything to grow. All of a column's are
            // looked at together, and only those that hold such a thing are gone into.
            let (mut places, mut found) = ([[0; 3]; 72], Vec::new());
            l.land.nature(true);
            for i in 0..(GROWING * 2 + 1).pow(2) {
                let (x, z) = (x + i % (GROWING * 2 + 1) - GROWING, z + i / (GROWING * 2 + 1) - GROWING);
                let mut bits = l.land.lively(x, z);
                let mut n = 0;
                while bits != 0 && n + 3 <= places.len() {
                    let y = floor + bits.trailing_zeros() as i32 * 16;
                    bits &= bits - 1;
                    for p in &mut places[n..n + 3] {
                        *p = here(t.block_random_pos(x * 16, y, z * 16, 15));
                    }
                    n += 3;
                }
                if n > 0 {
                    let lives = &l.land.blocks().lives;
                    l.land.probe(&places[..n], &mut |p, id| {
                        if lives[id as usize] {
                            found.push(p);
                        }
                    });
                }
                if l.raining || i as i64 % 16 == l.time % 16 {
                    r.blocks.tick_chunk_precipitation(l, t, ChunkPos::new(x, z));
                }
            }
            for p in found {
                r.blocks.random_tick(l, t, at(p));
            }
            l.land.nature(false);
            r.blocks.run_block_events(l, t);
            t.end_handling_tick();
            r.blocks.tick_block_entities(l, t);
        });
        self.shove(land.world());
        self.tread(land);
    }

    /// The blocks that pistons have on their way, and where their corners are `part` of a tick from now.
    pub fn under_way(&self, part: f32, land: &dyn World) -> Vec<(u16, [f64; 3])> {
        let mut out = Vec::new();
        for (p, m) in &self.course.ticks.moving_pistons {
            let far = m.progress_o + (m.progress - m.progress_o) * part;
            let d = crate::DIRS[m.direction as usize];
            let far = if m.extending { far - 1.0 } else { 1.0 - far } as f64;
            let at: [f64; 3] = std::array::from_fn(|i| here(*p)[i] as f64 + d[i] as f64 * far);
            let id = m.moved_state.0 as u16;
            if m.source && !m.extending {
                // The piston itself stays, and its head comes home.
                let b = land.blocks();
                let kind = if b.get(id).block == "sticky_piston" { "sticky" } else { "normal" };
                out.extend(b.alter(id, &[("extended", "true")]).map(|i| (i, here(*p).map(f64::from))));
                out.extend(b.exactly(&format!("piston_head[facing={},short=false,type={kind}]", b.property(id, "facing").unwrap_or("up"))).map(|i| (i, at)));
            } else {
                out.push((id, at));
            }
        }
        out
    }
    /// `PistonMovingBlockEntity.moveCollidedEntities`, for whole blocks.
    fn shove(&mut self, land: &dyn World) {
        for (p, m, next) in std::mem::take(&mut self.course.ticks.piston_pushes) {
            if land.blocks().get(m.moved_state.0 as u16).boxes.is_empty() {
                continue;
            }
            let way = crate::DIRS[m.movement_direction() as usize];
            let d = crate::DIRS[m.direction as usize];
            let far = if m.extending { next - 1.0 } else { 1.0 - next } as f64;
            let lo: [f64; 3] = std::array::from_fn(|i| here(p)[i] as f64 + d[i] as f64 * far);
            let axis = way.iter().position(|v| *v != 0).unwrap_or(1);
            // How far something has to go to be out of its way.
            let push = |b: [f64; 6]| -> Option<f64> {
                (0..3).all(|i| b[i] < lo[i] + 1.0 - 1e-6 && b[i + 3] > lo[i] + 1e-6).then(|| if way[axis] > 0 { lo[axis] + 1.0 - b[axis] } else { b[axis + 3] - lo[axis] }).filter(|by| *by < 0.6).map(|by| (by + 0.01) * way[axis] as f64)
            };
            let r = WIDTH as f64 / 2.0;
            let q = self.player.pos;
            if let Some(by) = push([q[0] - r, q[1], q[2] - r, q[0] + r, q[1] + self.player.height() as f64, q[2] + r]) {
                self.player.pos[axis] += by;
            }
            for m in &mut self.mobs {
                if let Some(by) = push(m.bounds(0.0)) {
                    m.at[axis] += by;
                }
            }
            for o in &mut self.drops {
                if let Some(by) = push([o.at[0] - 0.125, o.at[1], o.at[2] - 0.125, o.at[0] + 0.125, o.at[1] + 0.25, o.at[2] + 0.125]) {
                    o.at[axis] += by;
                }
            }
        }
    }

    /// Who stands in a block that feels it: plates, wires, rails.
    fn tread(&mut self, land: &mut dyn Land) {
        let Some(rules) = self.rules.clone() else { return };
        let p = &self.player;
        let r = WIDTH as f64 / 2.0;
        let me = [p.pos[0] - r, p.pos[1], p.pos[2] - r, p.pos[0] + r, p.pos[1] + p.height() as f64, p.pos[2] + r];
        let small = |p: [f64; 3]| [p[0] - 0.125, p[1], p[2] - 0.125, p[0] + 0.125, p[1] + 0.25, p[2] + 0.125];
        let mut felt = Vec::new();
        for b in std::iter::once(me).chain(self.mobs.iter().filter(|m| m.alive()).map(|m| m.bounds(0.0))).chain(self.drops.iter().map(|d| small(d.at))).chain(self.arrows.iter().map(|a| small(a.at))) {
            let (lo, hi): ([i32; 3], [i32; 3]) = (std::array::from_fn(|i| (b[i] + 1e-5).floor() as i32), std::array::from_fn(|i| (b[i + 3] - 1e-5).floor() as i32));
            // Only what lies at one's feet or hangs at one's knees.
            for y in lo[1]..=hi[1].min(lo[1] + 1) {
                for z in lo[2]..=hi[2] {
                    for x in lo[0]..=hi[0] {
                        if let Some(id) = land.block(x, y, z).filter(|&i| i != 0 && land.blocks().get(i).boxes.is_empty())
                            && rules.blocks.senses_entities(BlockStateId(id as u32))
                            && !felt.contains(&[x, y, z])
                        {
                            felt.push([x, y, z]);
                        }
                    }
                }
            }
        }
        for p in felt {
            self.act(land, |r, l, t| r.blocks.entity_inside(l, t, at(p)));
        }
    }

    /// Counts the ticks of columns that have come near, and puts by those of columns left behind.
    fn rouse_columns(&mut self, land: &mut dyn Land) {
        if !self.ticks.is_multiple_of(5) {
            return;
        }
        let here = (self.player.pos[0].floor() as i32 >> 4, self.player.pos[2].floor() as i32 >> 4);
        let far = |c: &(i32, i32)| (c.0 - here.0).abs().max((c.1 - here.1).abs());
        let now = self.ticks as i64;
        let c = &mut self.course;
        let gone: Vec<(i32, i32)> = c.awake.keys().filter(|p| far(p) > AWAKE + 3).copied().collect();
        for p in gone {
            c.awake.remove(&p);
            let (blocks, fluids) = c.ticks.remove_chunk(ChunkPos::new(p.0, p.1));
            if [&blocks, &fluids].into_iter().flatten().any(|t| t.count() > 0) {
                c.asleep.insert(p, (blocks, fluids));
            }
        }
        for z in -AWAKE - 1..=AWAKE + 1 {
            for x in -AWAKE - 1..=AWAKE + 1 {
                let p = (here.0 + x, here.1 + z);
                if c.awake.contains_key(&p) || land.block(p.0 * 16, 0, p.1 * 16).is_none() {
                    continue;
                }
                let at = ChunkPos::new(p.0, p.1);
                let _ = match c.asleep.remove(&p) {
                    Some((blocks, fluids)) => c.ticks.add_chunk(at, blocks.unwrap_or_default(), fluids.unwrap_or_default()),
                    None => c.ticks.add_empty_chunk(at),
                };
                c.awake.insert(p, ());
                for (fluid, s) in c.saved.extract_if(.., |s| (s.1.pos.x >> 4, s.1.pos.z >> 4) == p).collect::<Vec<_>>() {
                    let order = c.ticks.next_sub_tick();
                    let tick = s.unpack(now, order);
                    let _ = if fluid { c.ticks.fluids.schedule(tick) } else { c.ticks.blocks.schedule(tick) };
                }
            }
        }
        // Springs of new land, once their columns are awake.
        let Some(rules) = self.rules.clone() else { return };
        let mut wait = 1;
        let awake = &c.awake;
        let (near, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.runs).into_iter().partition(|p| awake.contains_key(&(p[0] >> 4, p[2] >> 4)));
        self.runs = rest.into();
        for p in near {
            let kind = land.block(p[0], p[1], p[2]).map_or(FluidKind::Empty, |id| rules.blocks.fluid(BlockStateId(id as u32)).kind());
            // Lava runs on every thirtieth tick, and with each step the light around it is another. Each spring gets
            // a tick of its own among those, or all that a lake sends down a cave would move at once.
            if matches!(kind, FluidKind::Lava | FluidKind::FlowingLava) {
                c.ticks.schedule_fluid(now, at(p), kind, 1 + c.springs * 7 % 30);
                c.springs = (c.springs + 1) % 30;
            } else if kind != FluidKind::Empty {
                c.ticks.schedule_fluid(now, at(p), kind, wait / 4);
                wait += 1;
            }
        }
    }

    /// Lines of a saved game for ticks still to come.
    pub(super) fn course_lines(&self) -> String {
        let now = self.ticks as i64;
        let c = &self.course;
        let mut out = String::new();
        let mut line = |fluid: bool, s: &SavedTick| out += &format!("tick {} {} {} {} {} {} {}\n", fluid as u8, s.kind.0, s.pos.x, s.pos.y, s.pos.z, s.delay, s.priority as i32);
        for p in c.awake.keys() {
            let p = ChunkPos::new(p.0, p.1);
            for (fluid, all) in [(false, &c.ticks.blocks), (true, &c.ticks.fluids)] {
                all.chunk(p).into_iter().flat_map(|t| t.pack(now)).for_each(|s| line(fluid, &s));
            }
        }
        for (blocks, fluids) in c.asleep.values() {
            for (fluid, all) in [(false, blocks), (true, fluids)] {
                all.iter().flat_map(|t| t.pack(now)).for_each(|s| line(fluid, &s));
            }
        }
        c.saved.iter().for_each(|(fluid, s)| line(*fluid, s));
        out
    }
    pub(super) fn course_line(&mut self, n: impl Fn(usize) -> Option<f64>) -> Option<()> {
        let v: [i32; 7] = [n(0)? as i32, n(1)? as i32, n(2)? as i32, n(3)? as i32, n(4)? as i32, n(5)? as i32, n(6)? as i32];
        let tick = SavedTick { kind: TickTypeId(v[1] as u32), pos: at([v[2], v[3], v[4]]), delay: v[5].max(0), priority: TickPriority::by_value(v[6]) };
        self.course.saved.push((v[0] != 0, tick));
        Some(())
    }

    /// What the rules say happens.
    fn happen(&mut self, land: &mut dyn Land, e: LevelEvent) {
        match e {
            LevelEvent::Sound { pos, sound, volume, pitch } => self.say(lasting(&sound), middle(here(pos)), volume, pitch),
            LevelEvent::LevelEvent { id, pos, data, .. } => self.signal(land, id, here(pos), data),
            LevelEvent::DropResources { pos, state } => {
                self.spoils(land.blocks(), state.0 as u16, here(pos), None);
            }
            LevelEvent::FallingBlock { pos, state, .. } => {
                let at = [pos.x as f64 + 0.5, pos.y as f64, pos.z as f64 + 0.5];
                self.falling.push(Falling { id: state.0 as u16, at, last: at, velocity: [0.0; 3], fuse: None });
            }
            LevelEvent::PrimeTnt { pos, .. } => {
                let at = [pos.x as f64 + 0.5, pos.y as f64, pos.z as f64 + 0.5];
                let id = land.blocks().item("tnt").unwrap_or(0);
                let velocity = self.primed();
                self.falling.push(Falling { id, at, last: at, velocity, fuse: Some(80) });
                self.say("entity.tnt.primed", at, 1.0, 1.0);
            }
            LevelEvent::Player { pos, effect, state } => self.answer(land, here(pos), state.0 as u16, effect),
            LevelEvent::BlockEntityEvent { .. } | LevelEvent::GameEvent { .. } | LevelEvent::TrailParticle { .. } => {}
            LevelEvent::BlockEvent { pos, kind, state } => self.stirs(land, here(pos), state.0 as u16, kind),
            // The generator that would grow them is not there yet: the block stays as it was.
            LevelEvent::GrowTree { pos, state, .. } => _ = self.sprout(land, here(pos), state.0 as u16),
            LevelEvent::PlaceFeature { pos, state, .. } => _ = self.set(land, here(pos), state.0 as u16),
            LevelEvent::ContainerLootTable { .. } => {}
        }
    }

    /// `LevelEventHandler.levelEvent`: the ones that blocks of this client send.
    pub(super) fn signal(&mut self, land: &mut dyn Land, id: i32, p: [i32; 3], data: i32) {
        let at = middle(p);
        let wild = |s: &mut Self| 2.6 + s.random.triangle() * 0.8;
        match id {
            1000 => self.say("block.dispenser.dispense", at, 1.0, 1.0),
            1001 => self.say("block.dispenser.fail", at, 1.0, 1.2),
            1002 => self.say("block.dispenser.launch", at, 1.0, 1.2),
            1009 => {
                let pitch = wild(self);
                self.say(if data == 0 { "block.fire.extinguish" } else { "entity.generic.extinguish_fire" }, at, 0.5, pitch);
            }
            1031 => {
                let pitch = self.random.float() * 0.1 + 0.9;
                self.say("block.anvil.land", at, 0.3, pitch);
            }
            1029 => self.say("block.anvil.destroy", at, 1.0, 1.0),
            1030 => self.say("block.anvil.use", at, 1.0, 1.0),
            1045 => self.say("block.pointed_dripstone.land", at, 2.0, 1.0),
            1046 => self.say("block.pointed_dripstone.drip_lava_into_cauldron", at, 2.0, 1.0),
            1047 => self.say("block.pointed_dripstone.drip_water_into_cauldron", at, 2.0, 1.0),
            1500 => self.say(if data > 0 { "block.composter.fill_success" } else { "block.composter.fill" }, at, 1.0, 1.0),
            1501 => self.hiss(p),
            1502 => {
                let pitch = wild(self);
                self.say("block.redstone_torch.burnout", at, 0.5, pitch);
                for _ in 0..5 {
                    let q = [p[0] as f64 + self.random.double() * 0.6 + 0.2, p[1] as f64 + self.random.double() * 0.6 + 0.2, p[2] as f64 + self.random.double() * 0.6 + 0.2];
                    self.puff(Bit::Smoke, q, [0.0; 3]);
                }
            }
            1505 => {
                self.say("item.bone_meal.use", at, 1.0, 1.0);
                self.sprinkle(p, data.max(1));
            },
            2000 | 2010 => {
                let d = crate::DIRS[data.clamp(0, 5) as usize];
                for _ in 0..10 {
                    let push = self.random.float() * 0.2 + 0.01;
                    let q: [f64; 3] = std::array::from_fn(|i| at[i] + d[i] as f64 * 0.6 + self.random.triangle() as f64 * 0.25);
                    let v = std::array::from_fn(|i| d[i] as f32 * push + self.random.gaussian() as f32 * 0.01);
                    self.puff(if id == 2010 { Bit::WhiteSmoke } else { Bit::Smoke }, q, v);
                }
            }
            2001 => {
                let id = data as u16;
                if id != 0 && (id as usize) < land.blocks().info.len() && !(land.blocks().get(id).fluid && !land.blocks().get(id).wet) {
                    self.crumble(land.blocks(), id, p);
                    self.sound(Sound::Block(Deed::Break, id), at);
                }
            }
            3003 => {
                for _ in 0..12 {
                    let q = p.map(|v| v as f64 + self.random.double());
                    self.puff(Bit::WaxOn, q, [0.0; 3]);
                }
            }
            2009 => {
                for _ in 0..8 {
                    let q = [p[0] as f64 + self.random.double(), p[1] as f64 + 1.2, p[2] as f64 + self.random.double()];
                    self.puff(Bit::Cloud, q, [0.0; 3]);
                }
            }
            _ => {}
        }
    }

    /// What using a block means for the player.
    fn answer(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16, effect: PlayerEffect) {
        match effect {
            PlayerEffect::OpenMenu => _ = self.open(land, p, id),
            PlayerEffect::EatCake => {
                self.eat(2, 0.4);
                self.sound(Sound::Named("entity.generic.eat"), middle(p));
            }
            PlayerEffect::GiveItem(name) => {
                if let Some(i) = items::by_name(land.blocks(), name.trim_start_matches("minecraft:")) {
                    let rest = self.inventory.give(Stack::new(i, 1));
                    if !rest.empty() {
                        self.pop(rest, p);
                    }
                }
            }
            PlayerEffect::DropItem(name) => {
                if let Some(i) = items::by_name(land.blocks(), name.trim_start_matches("minecraft:")) {
                    self.drop(Stack::new(i, 1), [p[0] as f64 + 0.5, p[1] as f64 + 1.01, p[2] as f64 + 0.5]);
                }
            }
            PlayerEffect::InteractLoot(table) => self.gather(land, p, id, table),
            PlayerEffect::Sleep => self.sleep(p),
            PlayerEffect::RespawnAnchor => {}
        }
    }
    /// `InteractLoot`: the tables of berries and honey, which are the game's data.
    fn gather(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16, table: &str) {
        let case = crate::loot::Case { is: &|k| land.blocks().property(id, k), tool: self.inventory.hand(), ..Default::default() };
        for f in crate::loot::from(table, &case, &mut self.random) {
            if let Some(s) = f.stack(land.blocks()) {
                self.pop(s, p);
            }
        }
    }
    /// `FlintAndSteelItem.useOn`: fire where it can be, on what burns too, or the way round a portal's frame.
    pub(super) fn ignite(&mut self, land: &mut dyn Land, p: [i32; 3]) -> bool {
        let (at, yaw) = (crate::rules::at(p), self.player.yaw);
        let ahead = crate::rules::side([3, 4, 2, 5][(yaw / std::f32::consts::FRAC_PI_2).round() as i32 as usize & 3]);
        let fire = self.act(land, |r, l, t| r.blocks.fire_can_be_placed_at(l, t, at, ahead).then(|| r.blocks.fire_state_for(l, t, at))).flatten();
        fire.is_some_and(|f| {
            self.change(land, p, f.0 as u16);
            true
        })
    }
    /// What the library leaves to the world: here only what this client has.
    fn stirs(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16, kind: &str) {
        let count = |k: &str| land.blocks().property(id, k).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
        match kind {
            "dispense" => self.dispense(land, p),
            "golem" => self.build_golem(land, p),
            "hatch_turtles" => self.hatch(p, Species::Turtle, count("eggs")),
            "hatch" => {
                let n = 2 + self.random.int(4);
                self.hatch(p, Species::Tadpole, n);
            }
            "note_particle" => {
                // `AllayAi.hearNoteblock`.
                for m in self.mobs.iter_mut().filter(|m| m.species == Species::Allay && distance2(m.at, middle(p)) < 256.0 && m.home.is_none_or(|h| h == p)) {
                    (m.home, m.count[3]) = (Some(p), 600);
                }
                let at = [p[0] as f64 + 0.5, p[1] as f64 + 1.2, p[2] as f64 + 0.5];
                let note = count("note") as f32 / 24.0;
                self.puff(Bit::Note, at, [note, 0.0, 0.0]);
            }
            "candle_smoke" => self.puff(Bit::Smoke, [p[0] as f64 + 0.5, p[1] as f64 + 0.6, p[2] as f64 + 0.5], [0.0, 0.1, 0.0]),
            "push_entities_up" => {
                let top = land.blocks().get(id).outline[4] as f64;
                let on = |at: [f64; 3]| at[0].floor() as i32 == p[0] && at[2].floor() as i32 == p[2] && (0.0..top).contains(&(at[1] - p[1] as f64));
                if on(self.player.pos) {
                    self.player.pos[1] = p[1] as f64 + top;
                }
                for m in self.mobs.iter_mut().filter(|m| on(m.at)) {
                    m.at[1] = p[1] as f64 + top;
                }
            }
            "pop_block_item" => {
                if let Some(i) = land.blocks().item(land.blocks().get(id).block) {
                    self.pop(Stack::new(i, 1), p);
                }
            }
            _ => {}
        }
    }
}

/// The game's yaw in degrees: 0 looks south, and it grows to the right.
fn yaw(ours: f32) -> f32 {
    ours.to_degrees()
}
pub type Shared = Option<Arc<Rules>>;
