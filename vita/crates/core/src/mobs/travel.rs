//! How mobs follow their ways: `PathNavigation`, the `MoveControl`s, `LookControl` and `LivingEntity.travel` of those that
//! walk, hop, swim and fly.
use super::goals::Cx;
use super::path::{self, Medium, Path};
use super::{Event, Goes, Mob, Move, Seen, Species, distance2, facing, flag, near, toward, wrap};
use crate::blocks::World;
use crate::player::sweep;
use crate::sound::Sound;

impl Mob {
    /// `PathNavigation.tick`: heads for the next node, and drops a way it gets nowhere on.
    pub(super) fn follow(&mut self, w: &dyn World) {
        self.nav.tick += 1;
        let (width, height) = (self.width(), self.height());
        let at = self.at;
        let speed = self.speed_now;
        let medium = self.medium();
        let nav = &mut self.nav;
        let Some(p) = &mut nav.path else { return };
        if p.done() {
            return;
        }
        let near = if width > 0.75 { width / 2.0 } else { 0.75 - width / 2.0 } as f64;
        let n = p.nodes[p.next];
        let half = (width + 1.0).floor() as f64 * 0.5;
        let close = (at[0] - (n[0] as f64 + half)).abs() < near && (at[2] - (n[2] as f64 + half)).abs() < near && (at[1] - n[1] as f64).abs() < 1.0;
        if close || medium == Medium::Ground && (self.on_ground || self.wet) && turns_back(p, at) {
            p.next += 1;
            (nav.stuck_check, nav.stuck_at) = (nav.tick, at);
        }
        if medium != Medium::Ground && nav.tick % 5 == 0 {
            // `WaterBoundPathNavigation.canMoveDirectly`: nodes in the open are cut short.
            let ahead = (p.next + 1..p.nodes.len().min(p.next + 7)).rev().find(|&i| {
                let to = p.nodes[i];
                let middle = [to[0] as f64 + 0.5, to[1] as f64 + 0.5, to[2] as f64 + 0.5];
                path::open_between(w, [at[0], at[1] + height as f64 * 0.5, at[2]], middle, medium, self.wet)
            });
            if let Some(i) = ahead {
                p.next = i;
            }
        }
        if nav.tick - nav.stuck_check > 100 {
            let least = (if speed >= 1.0 { speed } else { speed * speed } * 25.0) as f64;
            if distance2(at, nav.stuck_at) < (least * least).max(0.25) {
                nav.path = None;
                return;
            }
            (nav.stuck_check, nav.stuck_at) = (nav.tick, at);
        }
        if p.done() {
            return;
        }
        let n = p.nodes[p.next];
        if n == nav.node {
            nav.node_ticks += 1;
            if nav.node_ticks > 60 + (60.0 / speed.max(0.1)) as i32 {
                nav.path = None;
                return;
            }
        } else {
            (nav.node, nav.node_ticks) = (n, 0);
        }
        let mut to = p.spot(p.next, width);
        if medium == Medium::Ground {
            to[1] = path::floor(w, n[0], n[1], n[2]).max(n[1] as f64 - 1.0);
        }
        self.moving = Move::To(to);
        self.speed = nav.speed;
    }

    fn halt(&mut self) {
        (self.ahead, self.side, self.up) = (0.0, 0.0, 0.0);
    }
    /// The turn towards a place on its way.
    fn face(&mut self, to: [f64; 3], most: f32) {
        self.yaw = toward(self.yaw, facing(self.at, to).0, most);
    }
    /// `MoveControl.tick`, each after its own fashion.
    pub(super) fn steer(&mut self, cx: &mut Cx) {
        let own = self.pace * self.ills.pace() * if self.slowed() { 0.4 } else { 1.0 } * if self.baby() && self.hostile() { 1.5 } else { 1.0 };
        match self.kind().goes {
            Goes::Walk => self.walk(cx.w, own),
            Goes::Hop => {
                self.hop(cx);
                self.walk(cx.w, own);
            }
            Goes::Both if self.species == Species::Turtle => self.trudge(own),
            // `Drowned.DrownedMoveControl`: it swims only after somebody in the water, or up to the land.
            Goes::Both if self.species == Species::Drowned => {
                let foe = self.foe.and_then(|w| cx.foe(w));
                let lands = self.is(flag::HOMING);
                self.glides = self.wet && (lands || foe.is_some_and(|f| f.wet));
                if self.glides {
                    if lands || foe.is_some_and(|f| f.at[1] > self.at[1]) {
                        self.velocity[1] += 0.002;
                    }
                    self.swim(own, 0.0, 0.005);
                } else {
                    if !self.on_ground {
                        self.velocity[1] -= 0.008;
                    }
                    self.walk(cx.w, own);
                }
            }
            // `SmoothSwimmingMoveControl` on land: slowly, and only once it faces where it goes.
            Goes::Both if !self.wet => {
                let Move::To(to) = self.moving else { return self.halt() };
                self.moving = Move::Wait;
                self.face(to, 10.0);
                let off = wrap(facing(self.at, to).0 - self.yaw).abs();
                self.speed_now = self.speed * own * if self.species == Species::Axolotl { 0.5 } else { 0.1 } * (1.0 - ((off - 10.0) / 50.0).clamp(0.0, 1.0));
                (self.ahead, self.side) = (self.speed_now, 0.0);
            }
            Goes::Both => {
                let frog = self.species == Species::Frog;
                if frog {
                    self.velocity[1] += 0.005;
                }
                self.swim(own, if frog { 0.02 } else { 0.1 }, 0.0);
            }
            Goes::Swim => {
                self.velocity[1] += 0.005;
                self.swim(own, if self.species == Species::Dolphin { 0.02 } else { 0.011 }, 0.0);
            }
            Goes::Fish => {
                if self.under || self.wet {
                    self.velocity[1] += 0.005;
                }
                if !self.wet && self.on_ground {
                    // Fish on land flop about.
                    let (a, b) = (self.random.float(), self.random.float());
                    self.velocity = [self.velocity[0] + (a * 2.0 - 1.0) * 0.05, self.velocity[1] + 0.4, self.velocity[2] + (b * 2.0 - 1.0) * 0.05];
                    self.on_ground = false;
                    let name = match self.species {
                        Species::Cod => "entity.cod.flop",
                        Species::Salmon => "entity.salmon.flop",
                        Species::TropicalFish => "entity.tropical_fish.flop",
                        Species::Pufferfish => "entity.puffer_fish.flop",
                        _ => "entity.tadpole.flop",
                    };
                    self.say(name, cx.events);
                }
                self.swim(own, 0.0, 0.0);
            }
            Goes::Guard => {
                let moving = matches!(self.moving, Move::To(_)) && !self.idle_nav();
                if moving {
                    let t = (self.age + self.id as i32) as f32;
                    let push = (t * 0.5).sin() * 0.05;
                    let (s, c) = self.yaw.to_radians().sin_cos();
                    let rise = (t * 0.75).sin() * 0.05;
                    self.velocity = [self.velocity[0] + push * c, self.velocity[1] + rise * (s + c) * 0.25, self.velocity[2] + push * s];
                }
                self.set(flag::DANCE, moving);
                self.swim(own, 0.0, 0.0);
            }
            Goes::Fly => self.fly(own),
            Goes::Squid | Goes::Flutter => {}
            Goes::Swoop => self.swoop(),
            Goes::Ghost => {
                // `Vex.VexMoveControl`.
                if let Move::To(to) = self.moving {
                    let d: [f64; 3] = std::array::from_fn(|i| to[i] - self.at[i]);
                    let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
                    if l < 0.53 {
                        self.moving = Move::Wait;
                        self.velocity = self.velocity.map(|v| v * 0.5);
                    } else {
                        (0..3).for_each(|i| self.velocity[i] += (d[i] * self.speed as f64 * 0.05 / l) as f32);
                        self.yaw = match self.foe.and_then(|f| cx.foe(f)) {
                            Some(f) => facing(self.at, f.at).0,
                            None => -self.velocity[0].atan2(self.velocity[2]).to_degrees(),
                        };
                        self.body_yaw = self.yaw;
                    }
                }
            }
            Goes::Cube => self.bounce(cx, own),
        }
    }
    /// `Turtle.TurtleMoveControl`: far from home it swims slowly, and on land it hardly gets on.
    fn trudge(&mut self, own: f32) {
        let mut speed = self.speed_now;
        if self.wet {
            self.velocity[1] += 0.005;
            if self.home.is_none_or(|h| distance2(self.at, h.map(|v| v as f64 + 0.5)) > 256.0) {
                speed = (speed / 2.0).max(0.08);
            }
            if self.baby() {
                speed = (speed / 3.0).max(0.06);
            }
        } else if self.on_ground {
            speed = (speed / 2.0).max(0.06);
        }
        self.side = 0.0;
        if let Move::To(to) = self.moving
            && !self.idle_nav()
        {
            let d: [f64; 3] = std::array::from_fn(|i| to[i] - self.at[i]);
            let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-5);
            self.face(to, 90.0);
            self.body_yaw = self.yaw;
            speed += (self.speed * own - speed) * 0.125;
            self.velocity[1] += speed * (d[1] / l) as f32 * 0.1;
        } else {
            speed = 0.0;
        }
        self.moving = Move::Wait;
        (self.speed_now, self.ahead) = (speed, speed);
    }
    fn walk(&mut self, w: &dyn World, own: f32) {
        match self.moving {
            Move::Strafe(ahead, side) => {
                self.speed_now = 0.25 * own;
                let (s, c) = self.yaw.to_radians().sin_cos();
                let step = [side * c - ahead * s, ahead * c + side * s];
                let to = [self.at[0] + step[0] as f64, self.at[1], self.at[2] + step[1] as f64].map(|v| v.floor() as i32);
                let safe = path::kind(w, to[0], to[1], to[2]) == path::Kind::Walkable;
                (self.ahead, self.side) = if safe { (ahead, side) } else { (0.0, 0.0) };
                self.moving = Move::Wait;
            }
            Move::To(to) => {
                self.moving = Move::Wait;
                self.side = 0.0;
                let d: [f64; 3] = std::array::from_fn(|i| to[i] - self.at[i]);
                if d.iter().map(|v| v * v).sum::<f64>() < 2.5e-7 {
                    self.ahead = 0.0;
                    return;
                }
                self.face(to, 90.0);
                self.speed_now = self.speed * own;
                self.ahead = self.speed_now;
                let feet = self.at.map(|v| v.floor() as i32);
                let step = if self.is_tall_stepper() { 1.0 } else { 0.6 };
                let ledge = d[1] > step && d[0] * d[0] + d[2] * d[2] < (self.width().max(1.0) as f64);
                let inside = w.info(feet[0], feet[1], feet[2]).is_some_and(|i| i.way != crate::blocks::Way::Fence && i.boxes.iter().any(|b| self.at[1] < feet[1] as f64 + b[4] as f64 - 1e-3));
                if (ledge || inside) && self.kind().goes != Goes::Hop {
                    self.jump = true;
                    self.moving = Move::Jumping;
                }
            }
            Move::Jumping => {
                self.speed_now = self.speed * own;
                self.ahead = self.speed_now;
                if self.on_ground || self.wet {
                    self.moving = Move::Wait;
                }
            }
            Move::Wait => (self.ahead, self.side) = (0.0, 0.0),
        }
    }
    /// Horses, golems and the like walk up whole blocks.
    fn is_tall_stepper(&self) -> bool {
        use Species as S;
        matches!(self.species, S::IronGolem | S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse | S::Llama | S::TraderLlama | S::Ravager | S::Enderman | S::Camel | S::Frog | S::Turtle | S::Axolotl | S::Drowned | S::Creaking)
    }
    /// `Rabbit`'s jump and move controls: it gets on by leaps alone, with a rest after each.
    fn hop(&mut self, cx: &mut Cx) {
        self.count[0] = (self.count[0] - 1).max(0);
        if self.on_ground {
            if !self.is(flag::POUNCE) {
                self.count[0] = if self.speed < 2.2 { 10 } else { 3 };
                self.play(0, false);
            }
            if let Move::To(to) = self.moving {
                if self.count[0] == 0 {
                    self.face(to, 90.0);
                    let climbs = to[1] > self.at[1] + 0.5;
                    self.velocity[1] = if climbs || self.bumped { 0.5 } else if self.speed <= 0.6 { 0.2 } else { 0.3 } * 0.42 / 0.42;
                    let (s, c) = self.yaw.to_radians().sin_cos();
                    let push = if self.velocity[0].powi(2) + self.velocity[2].powi(2) < 0.01 { 0.1 } else { 0.0 };
                    (self.velocity[0], self.velocity[2]) = (self.velocity[0] - s * push, self.velocity[2] + c * push);
                    self.on_ground = false;
                    self.play(0, true);
                    self.say("entity.rabbit.jump", cx.events);
                } else {
                    self.moving = Move::Wait;
                }
            }
        }
        self.set(flag::POUNCE, self.on_ground);
    }
    /// `FishMoveControl`, `SmoothSwimmingMoveControl` and their kin: `along` is how much of its speed goes the way it
    /// looks, `push` what it adds of its own besides.
    fn swim(&mut self, own: f32, along: f32, push: f32) {
        let Move::To(to) = self.moving else {
            self.speed_now = 0.0;
            return self.halt();
        };
        self.moving = Move::Wait;
        if self.idle_nav() || !self.wet {
            self.speed_now = 0.0;
            return self.halt();
        }
        let d: [f64; 3] = std::array::from_fn(|i| to[i] + if i == 1 { 0.2 } else { 0.0 } - self.at[i]);
        let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        if l < 5e-4 {
            return self.halt();
        }
        let speed = self.speed * own;
        if along > 0.0 {
            self.face(to, 10.0);
            (self.body_yaw, self.head_yaw) = (self.yaw, self.yaw);
            let nod = facing(self.at, [to[0], to[1] + 0.2, to[2]]).1.clamp(-85.0, 85.0);
            self.pitch = toward(self.pitch, nod, 5.0);
            self.speed_now = speed * along;
            let (s, c) = self.pitch.to_radians().sin_cos();
            (self.ahead, self.up) = (c * speed, -s * speed);
        } else {
            self.face(to, 90.0);
            self.body_yaw = self.yaw;
            self.speed_now += (speed - self.speed_now) * 0.125;
            self.ahead = self.speed_now;
            self.velocity[1] += self.speed_now * (d[1] / l) as f32 * 0.1;
            if push > 0.0 {
                self.velocity[0] += self.speed_now * (d[0] / l) as f32 * push;
                self.velocity[2] += self.speed_now * (d[2] / l) as f32 * push;
            }
        }
    }
    /// `FlyingMoveControl`.
    fn fly(&mut self, own: f32) {
        if let Move::To(to) = self.moving {
            self.moving = Move::Wait;
            self.afloat = true;
            let d: [f64; 3] = std::array::from_fn(|i| to[i] - self.at[i]);
            if d.iter().map(|v| v * v).sum::<f64>() < 2.5e-7 {
                return self.halt();
            }
            self.face(to, 90.0);
            let flying = match self.species {
                Species::Bee => 0.6,
                Species::Parrot => 0.4,
                _ => 0.1,
            };
            self.speed_now = self.speed * if self.on_ground && self.species != Species::Allay { own } else { flying };
            self.ahead = self.speed_now;
            self.up = if d[1].abs() < 0.05 { 0.0 } else if d[1] > 0.0 { self.speed_now } else { -self.speed_now };
        } else {
            // A parrot sinks when it goes nowhere; the others hover.
            self.afloat = self.species != Species::Parrot;
            self.halt();
        }
    }
    /// `Phantom.PhantomMoveControl`.
    fn swoop(&mut self) {
        let mut most = self.speed_now.max(0.1);
        if self.bumped {
            self.yaw += 180.0;
            most = 0.1;
        }
        let d: [f64; 3] = std::array::from_fn(|i| self.aim[i] - self.at[i]);
        let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
        if flat > 1e-5 {
            let k = 1.0 - (d[1] * 0.7).abs() / flat;
            let (x, z) = (d[0] * k, d[2] * k);
            let flat = (x * x + z * z).sqrt();
            let whole = (x * x + z * z + d[1] * d[1]).sqrt();
            let was = self.yaw;
            let a = wrap(self.yaw + 90.0);
            let b = wrap((z.atan2(x) as f32).to_degrees());
            self.yaw = a + wrap(b - a).clamp(-4.0, 4.0) - 90.0;
            self.body_yaw = self.yaw;
            most = if wrap(was - self.yaw).abs() < 3.0 { (most + 0.005 * (1.8 / most)).min(1.8) } else { (most - 0.025).max(0.2) };
            self.pitch = -((-d[1]).atan2(flat) as f32).to_degrees();
            let turn = (self.yaw + 90.0).to_radians();
            let nod = self.pitch.to_radians();
            let want = [most * turn.cos() * (x / whole).abs() as f32, most * nod.sin() * (d[1] / whole).abs() as f32, most * turn.sin() * (z / whole).abs() as f32];
            (0..3).for_each(|i| self.velocity[i] += (want[i] - self.velocity[i]) * 0.2);
        }
        self.speed_now = most;
    }
    /// `AbstractCubeMob`'s way: it turns, waits, and jumps. `count[0]` is the wait, `v[2]` the way it wants to go.
    fn bounce(&mut self, cx: &mut Cx, own: f32) {
        self.yaw = toward(self.yaw, self.v[2], 90.0);
        (self.head_yaw, self.body_yaw) = (self.yaw, self.yaw);
        let Move::To(_) = self.moving else {
            self.ahead = 0.0;
            return;
        };
        self.moving = Move::Wait;
        self.speed_now = self.speed * own;
        if self.on_ground {
            self.count[0] -= 1;
            if self.count[0] < 0 {
                self.count[0] = self.random.int(20) + 10;
                if self.count[2] == 1 {
                    self.count[0] /= 3;
                }
                self.ahead = self.speed_now;
                self.leap();
                let name = match (self.species, self.size) {
                    (Species::SulfurCube, _) => "entity.sulfur_cube.jump",
                    (_, ..=1) => "entity.slime.jump_small",
                    _ => "entity.slime.jump",
                };
                cx.events.push(Event::Sound { sound: Sound::Named(name), at: self.at, high: if self.size <= 1 { 1.4 } else { 0.8 } });
            } else {
                (self.ahead, self.speed_now) = (0.0, 0.0);
            }
        } else {
            self.ahead = self.speed_now;
        }
    }
    /// `LivingEntity.jumpFromGround`.
    pub(super) fn leap(&mut self) {
        self.velocity[1] = match self.species {
            Species::Horse => self.spring,
            Species::SkeletonHorse => 0.7,
            Species::Donkey | Species::Mule | Species::Llama | Species::TraderLlama => 0.5,
            Species::ZombieHorse => 0.6,
            _ => 0.42,
        };
        self.on_ground = false;
    }

    /// `LookControl.tick`.
    pub(super) fn turn_head(&mut self) {
        if matches!(self.kind().goes, Goes::Squid | Goes::Flutter | Goes::Swoop | Goes::Cube) || self.is(flag::SLEEP) {
            return;
        }
        let smooth = matches!(self.kind().goes, Goes::Swim) || matches!(self.species, Species::Axolotl);
        let most = match self.species {
            Species::Dolphin | Species::Axolotl => 1.0,
            Species::Frog => 5.0,
            Species::Goat => 15.0,
            Species::Armadillo => 32.0,
            Species::Ravager => 45.0,
            Species::Camel | Species::Breeze => 30.0,
            _ => 75.0,
        };
        let steers = smooth && !self.idle_nav() && self.wet;
        if !smooth {
            self.pitch = 0.0;
        }
        if self.look_at.ticks > 0 {
            self.look_at.ticks -= 1;
            let (yaw, nod) = facing(self.eye(), self.look_at.at);
            self.head_yaw = toward(self.head_yaw, yaw, self.look_at.yaw_speed);
            if !steers {
                self.pitch = toward(self.last.pitch, nod, self.look_at.pitch_max);
            }
        } else {
            if smooth && !steers {
                self.pitch = toward(self.pitch, 0.0, 5.0);
            }
            self.head_yaw = toward(self.head_yaw, self.body_yaw, 10.0);
        }
        if smooth {
            // The whole body comes round after the head.
            let d = wrap(self.head_yaw - self.body_yaw);
            if d.abs() > 10.0 {
                self.body_yaw += 4.0 * d.signum();
            }
        } else if !self.idle_nav() || self.species == Species::Goat {
            self.head_yaw = near(self.head_yaw, self.body_yaw, most);
        }
    }

    /// `BodyRotationControl.clientTick`.
    pub(super) fn turn_body(&mut self) {
        if matches!(self.kind().goes, Goes::Squid | Goes::Swoop | Goes::Cube | Goes::Ghost) || self.mount.is_some() {
            return;
        }
        let moved = (self.at[0] - self.last.at[0]).powi(2) + (self.at[2] - self.last.at[2]).powi(2);
        if moved > 2.5e-7 {
            self.body_yaw = self.yaw;
            self.head_yaw = near(self.head_yaw, self.body_yaw, 75.0);
            (self.steady_head, self.steady) = (self.head_yaw, 0);
        } else if wrap(self.head_yaw - self.steady_head).abs() > 15.0 {
            (self.steady_head, self.steady) = (self.head_yaw, 0);
            self.body_yaw = near(self.body_yaw, self.head_yaw, 75.0);
        } else {
            self.steady += 1;
            if self.steady > 10 {
                let part = ((self.steady - 10) as f32 / 10.0).min(1.0);
                self.body_yaw = near(self.body_yaw, self.head_yaw, 75.0 * (1.0 - part));
            }
        }
    }

    /// Mobs do not stand inside each other.
    pub(super) fn push(&mut self, others: &[Seen]) {
        if matches!(self.kind().goes, Goes::Flutter | Goes::Ghost | Goes::Swoop) {
            return;
        }
        let (width, height) = (self.width(), self.height());
        for o in others {
            // Most are far away; that is found out first.
            let x = (self.at[0] - o.at[0]) as f32;
            if x.abs() > 2.5 || o.id == self.id || Some(o.id) == self.rider || (self.at[1] - o.at[1]).abs() > height.max(o.height) as f64 {
                continue;
            }
            let z = (self.at[2] - o.at[2]) as f32;
            let reach = (width + o.width) / 2.0;
            if x.abs() < reach && z.abs() < reach {
                let l = x.abs().max(z.abs()).max(0.01).sqrt();
                let k = 0.05 * (1.0 / l).min(1.0) / l;
                self.velocity[0] += x * k;
                self.velocity[2] += z * k;
            }
        }
    }

    /// `Entity.moveRelative`: adds a push the way it faces.
    fn go(&mut self, speed: f32) {
        let mut i = [self.side, self.up, self.ahead].map(|v| v * 0.98);
        let l = i.iter().map(|v| v * v).sum::<f32>().sqrt();
        if l > 1.0 {
            i = i.map(|v| v / l);
        }
        let (s, c) = self.yaw.to_radians().sin_cos();
        self.velocity[0] += (i[0] * c - i[2] * s) * speed;
        self.velocity[1] += i[1] * speed;
        self.velocity[2] += (i[2] * c + i[0] * s) * speed;
    }
    /// `LivingEntity.travel` on the ground, in the air and in water.
    pub(super) fn travel(&mut self, w: &dyn World) {
        let k = self.kind();
        let ground = matches!(k.goes, Goes::Walk | Goes::Hop | Goes::Cube) || k.goes == Goes::Both && (!self.wet || self.species == Species::Drowned && !(self.glides && self.under));
        if ground {
            self.up = 0.0;
        }
        // What it stands on and in.
        let feel = |dy: f64| w.info(self.at[0].floor() as i32, (self.at[1] + dy).floor() as i32, self.at[2].floor() as i32).map(|i| (i.feel, i.block));
        let (under, inside) = (feel(-0.500_001).unwrap_or_default(), feel(0.01).unwrap_or_default());
        let slip = if self.on_ground { under.0.friction } else { 1.0 };
        let swims = self.wet && !ground;
        match k.goes {
            Goes::Squid | Goes::Swoop | Goes::Ghost => {}
            _ if swims => self.go(match self.species {
                Species::Turtle | Species::Guardian | Species::ElderGuardian => 0.1,
                Species::Cod | Species::Salmon | Species::TropicalFish | Species::Pufferfish | Species::Tadpole | Species::Drowned => 0.01,
                Species::Bee | Species::Parrot | Species::Allay | Species::Bat => 0.02,
                _ => self.speed_now,
            }),
            Goes::Fly if self.species == Species::Allay => self.go(self.speed_now),
            _ => self.go(if self.wet { 0.02 } else if !self.on_ground { if self.rode { self.speed_now * 0.1 } else { 0.02 } } else { self.speed_now * 0.216 / slip.powi(3) }),
        }
        let size = [self.width(), self.height()];
        // `makeStuckInBlock`: webs, bushes and loose snow hold most of them back.
        let held = inside.0.hold[0] > 0.0
            && !matches!((inside.1, self.species), ("cobweb", Species::Spider | Species::CaveSpider) | ("powder_snow", Species::Frostbite | Species::Fox | Species::Rabbit | Species::Silverfish) | ("sweet_berry_bush", Species::Fox | Species::Bee));
        let want: [f32; 3] = if held { std::array::from_fn(|i| self.velocity[i] * inside.0.hold[i]) } else { self.velocity };
        let mut got = if k.goes == Goes::Ghost { want } else { sweep(self.at, want, size, w) };
        if self.on_ground && (got[0] != want[0] || got[2] != want[2]) {
            // Up half steps without a jump, as all walkers.
            let step = if self.is_tall_stepper() { 1.0 } else { 0.6 };
            let up = sweep(self.at, [0.0, step, 0.0], size, w)[1];
            let lifted = [self.at[0], self.at[1] + up as f64, self.at[2]];
            let across = sweep(lifted, [want[0], 0.0, want[2]], size, w);
            let there = [lifted[0] + across[0] as f64, lifted[1], lifted[2] + across[2] as f64];
            if across[0].powi(2) + across[2].powi(2) > got[0].powi(2) + got[2].powi(2) + 1e-7 {
                got = [across[0], up + sweep(there, [0.0, -up, 0.0], size, w)[1], across[2]];
            }
        }
        (0..3).for_each(|i| self.at[i] += got[i] as f64);
        self.bumped = got[0] != want[0] || got[2] != want[2];
        let landed = want[1] < 0.0 && got[1] != want[1];
        self.on_ground = landed || (self.on_ground && want[1] == 0.0);
        if landed && self.fall > 0.0 {
            // `calculateFallDamage`: how far each falls unharmed, what is left of the rest, and what the ground takes off.
            let (safe, part, less) = match self.species {
                Species::Goat => (3.0, 1.0, 10.0),
                Species::Frog => (3.0, 1.0, 5.0),
                Species::Fox => (5.0, 1.0, 0.0),
                Species::Horse | Species::Donkey | Species::Mule | Species::SkeletonHorse | Species::ZombieHorse | Species::Llama | Species::TraderLlama | Species::Camel => (6.0, 0.5, 0.0),
                _ => (3.0, 1.0, 0.0),
            };
            let soft = match under.1 {
                "hay_block" | "honey_block" => 0.2,
                "slime_block" => 0.0,
                n if n.ends_with("_bed") => 0.5,
                _ => 1.0,
            };
            self.thud = ((self.fall + 1e-6 - safe).max(0.0) * soft * part).floor() - less;
            if self.species == Species::Creeper {
                self.swell = (self.swell + (self.fall * 1.5) as i32).min(super::FUSE - 5);
            }
        }
        self.fall = if landed || self.wet || held || k.light || matches!(k.goes, Goes::Ghost) { 0.0 } else { self.fall - got[1].min(0.0) };
        let mut v = if held { [0.0; 3] } else { self.velocity };
        (0..3).filter(|&i| got[i] != want[i] && (i == 1 || got[i].abs() < want[i].abs())).for_each(|i| v[i] = 0.0);
        let climbs = matches!(self.species, Species::Spider | Species::CaveSpider);
        if climbs && self.bumped {
            v[1] = 0.2;
            self.fall = 0.0;
        }
        // Most sink slowly where they have nobody in mind.
        let sinks = match self.species {
            Species::Frog | Species::Axolotl | Species::Nautilus | Species::ZombieNautilus | Species::Drowned => false,
            Species::Turtle => self.foe.is_none() && !(self.is(flag::HOMING) && self.home.is_some_and(|h| distance2(self.at, h.map(f64::from)) < 400.0)),
            Species::Guardian | Species::ElderGuardian => self.foe.is_none() && !self.is(flag::DANCE),
            _ => self.foe.is_none(),
        };
        match k.goes {
            // It pushes itself on, `ways::squid`.
            Goes::Squid => {
                if !self.wet {
                    v = [0.0, (v[1] - 0.08) * 0.98, 0.0];
                }
            }
            Goes::Swoop => {
                let drag = if self.alive() { 0.91 } else { 0.98 };
                v.iter_mut().for_each(|a| *a *= drag);
                if !self.alive() {
                    v[1] -= 0.08;
                }
            }
            Goes::Ghost => v = [v[0] * 0.91, v[1] * 0.98, v[2] * 0.91],
            _ if swims && !matches!(k.goes, Goes::Fly | Goes::Flutter) => {
                v.iter_mut().for_each(|a| *a *= 0.9);
                if sinks {
                    v[1] -= 0.005;
                }
            }
            Goes::Fly if self.afloat => v.iter_mut().for_each(|a| *a *= 0.91),
            _ if self.wet => {
                let drag = match self.species {
                    Species::PolarBear => 0.98,
                    Species::SkeletonHorse => 0.96,
                    _ => 0.8,
                };
                v = [v[0] * drag, v[1] * 0.8 - 0.005, v[2] * drag];
                if self.bumped {
                    v[1] = 0.3;
                }
            }
            _ if self.is(flag::SOARS) && !self.on_ground => v[1] -= 0.08,
            _ => {
                let factor = if inside.0.speed != 1.0 { inside.0.speed } else { under.0.speed };
                v[0] *= slip * 0.91 * factor;
                v[2] *= slip * 0.91 * factor;
                v[1] = (v[1] - 0.08) * 0.98;
                if matches!(self.species, Species::Parrot | Species::Chicken) && !self.on_ground && v[1] < 0.0 {
                    v[1] *= 0.6;
                }
            }
        }
        self.velocity = v;
        // `WalkAnimationState.update`.
        let moved = (((self.at[0] - self.last.at[0]).powi(2) + (self.at[2] - self.last.at[2]).powi(2)).sqrt()) as f32;
        let quick = match self.species {
            Species::Frog => 25.0,
            Species::Camel if self.is(flag::SIT) => 0.0,
            _ => 4.0,
        };
        self.limb_speed += ((moved * quick).min(1.0) - self.limb_speed) * 0.4;
        self.limb += self.limb_speed;
        self.step += if self.on_ground { moved } else { 0.0 };
    }
}

/// Whether the next node lies the other way from this one: then this one has been passed.
fn turns_back(p: &Path, at: [f64; 3]) -> bool {
    let Some(next) = p.nodes.get(p.next + 1) else { return false };
    let middle = |n: &[i32; 3]| [n[0] as f64 + 0.5 - at[0], n[1] as f64 - at[1], n[2] as f64 + 0.5 - at[2]];
    let (a, b) = (middle(&p.nodes[p.next]), middle(next));
    let len = |v: &[f64; 3]| v.iter().map(|v| v * v).sum::<f64>();
    len(&a) < 4.0 && (len(&b) < len(&a) || len(&a) < 0.5) && (0..3).map(|i| a[i] * b[i]).sum::<f64>() < 0.0
}
