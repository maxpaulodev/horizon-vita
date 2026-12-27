//! What each kind of mob wants, and the goals that are only for some.
use super::*;

fn people(_: &Mob, s: &Seen) -> bool {
    matches!(s.species, Species::Villager | Species::WanderingTrader | Species::IronGolem)
}
fn bony(s: Species) -> bool {
    matches!(s, Species::Skeleton | Species::Stray | Species::Bogged | Species::Parched)
}
fn small_turtle(s: &Seen) -> bool {
    s.species == Species::Turtle && s.baby && !s.wet
}
fn schooling(s: Species) -> bool {
    matches!(s, Species::Cod | Species::Salmon | Species::TropicalFish)
}

impl Goals {
    pub fn of(s: Species) -> Self {
        use Species as S;
        let mut g = Goals::default();
        // Lists that several share.
        let farm = |g: &mut Goals, panic: f32, tempt: f32, parent: f32| {
            g.add(1, Panic(panic));
            g.add(2, Breed::new(1.0));
            g.add(3, Tempt::new(tempt));
            g.add(4, FollowParent::new(parent));
        };
        let look = |g: &mut Goals, at: i32, range: f64| {
            g.add(at, LookAtPlayer::new(range));
            g.add(at + 1, LookAround::default());
        };
        match s {
            S::Pig => farm(&mut g, 1.25, 1.2, 1.1),
            S::Cow | S::Mooshroom => farm(&mut g, 2.0, 1.25, 1.25),
            S::Sheep => {
                farm(&mut g, 1.25, 1.1, 1.1);
                g.add(5, Graze(0));
            }
            S::Chicken => farm(&mut g, 1.4, 1.0, 1.1),
            S::Goat => {
                farm(&mut g, 2.0, 1.25, 1.25);
                g.add(5, Ram::default());
                g.add(5, Spring::goat());
            }
            S::Horse | S::Donkey | S::Mule | S::ZombieHorse | S::SkeletonHorse => {
                farm(&mut g, 1.2, 1.25, 1.0);
                g.add(9, Rear(0));
            }
            S::Llama | S::TraderLlama => {
                g.add(2, Caravan(None));
                g.add(3, Ranged::new(1.25, 40, 40, 20.0, spit));
                farm(&mut g, 1.2, 1.25, 1.0);
                g.add(1, Revenge(0.0));
                g.add(2, Hunt::of(|_, s| s.species == S::Wolf && !s.tame, 16));
            }
            S::Rabbit => {
                farm(&mut g, 2.2, 1.0, 1.0);
                g.add(4, Avoid::new(|m, cx| danger(m, cx, 8.0, true, |s| s.species == S::Wolf || s.species.kind().hostile() && distance2(m.at, s.at) < 16.0), 2.2, 2.2));
            }
            S::Fox => {
                g.add(1, Planted(0));
                g.add(2, Panic(2.2));
                g.add(3, Breed::new(1.0));
                g.add(4, Avoid::new(|m, cx| if m.is(flag::TAME) { None } else { danger(m, cx, 16.0, !cx.player.sneaks, |s| matches!(s.species, S::Wolf | S::PolarBear) && !s.tame && distance2(m.at, s.at) < 64.0) }, 1.6, 1.4));
                g.add(5, Stalk);
                g.add(6, Pounce);
                g.add(6, Shelter);
                g.add(7, Melee::new(1.2));
                g.add(7, FoxSleep(0));
                g.add(8, FollowParent::new(1.25));
                g.add(10, SeekFood);
                g.add(13, FoxSit(0));
                g.add(1, Revenge(0.0));
                g.add(4, Hunt::of(|m, s| if m.look == 0 { matches!(s.species, S::Chicken | S::Rabbit) || small_turtle(s) } else { schooling(s.species) }, 10));
                g.add(6, Hunt::of(|m, s| if m.look != 0 { matches!(s.species, S::Chicken | S::Rabbit) } else { schooling(s.species) }, 20));
            }
            S::Wolf => {
                g.add(1, Panic(1.5));
                g.add(2, Sit);
                g.add(3, Avoid::new(|m, cx| if m.is(flag::TAME) { None } else { danger(m, cx, 24.0, false, |s| matches!(s.species, S::Llama | S::TraderLlama) && s.id % 5 == 0) }, 1.5, 1.5));
                g.add(4, Leap(0.4));
                g.add(5, Melee::new(1.0));
                g.add(6, FollowOwner { near: 2.0, far: 10.0, wait: 0 });
                g.add(7, Breed::new(1.0));
                g.add(7, FollowParent::new(1.0));
                g.add(9, Beg(0));
                g.add(1, Guard);
                g.add(3, Revenge(16.0));
                g.add(5, Hunt::of(|m, s| !m.is(flag::TAME) && (matches!(s.species, S::Sheep | S::Rabbit | S::Fox) || small_turtle(s)), 10));
                g.add(7, Hunt::of(|_, s| bony(s.species), 10));
            }
            S::Cat => {
                g.add(1, Panic(1.5));
                g.add(2, Sit);
                g.add(4, Tempt::new(0.6));
                g.add(4, Avoid::new(|m, cx| if m.is(flag::TAME) || cx.player.holds.is_some_and(|t| m.eats(t)) { None } else { danger(m, cx, 16.0, true, |_| false) }, 0.8, 1.33));
                g.add(6, FollowOwner { near: 5.0, far: 10.0, wait: 0 });
                g.add(7, CatNap(0));
                g.add(8, Leap(0.3));
                g.add(9, Melee::new(0.8));
                g.add(10, Breed::new(0.8));
                g.add(10, FollowParent::new(1.0));
                g.add(1, Hunt::of(|m, s| !m.is(flag::TAME) && (s.species == S::Rabbit || small_turtle(s)), 10));
            }
            S::Ocelot => {
                g.add(3, Tempt::new(0.6));
                g.add(4, Avoid::new(|m, cx| if m.is(flag::TAME) || cx.player.holds.is_some_and(|t| m.eats(t)) { None } else { danger(m, cx, 16.0, true, |_| false) }, 0.8, 1.33));
                g.add(7, Leap(0.3));
                g.add(8, Melee::new(0.8));
                g.add(9, Breed::new(0.8));
                g.add(1, Hunt::of(|_, s| s.species == S::Chicken || small_turtle(s), 10));
            }
            S::Parrot => {
                g.add(0, Panic(1.25));
                g.add(2, Sit);
                g.add(2, FollowOwner { near: 1.0, far: 5.0, wait: 0 });
                g.add(3, FlyAbout { speed: 1.0, every: 60 });
            }
            S::Panda => {
                g.add(2, Panic(2.0));
                g.add(2, Breed::new(1.0));
                g.add(3, Melee::new(1.2));
                g.add(4, Tempt::new(1.0));
                g.add(6, Avoid::new(|m, cx| if m.look == 2 { danger(m, cx, 8.0, true, |s| s.species.kind().hostile() && distance2(m.at, s.at) < 16.0) } else { None }, 2.0, 2.0));
                g.add(7, PandaSit(0));
                g.add(8, PandaBack(0));
                g.add(8, PandaSneeze);
                g.add(12, PandaRoll);
                g.add(13, FollowParent::new(1.25));
                g.add(1, Revenge(0.0));
            }
            S::PolarBear => {
                g.add(1, Melee { bear: true, ..Melee::new(1.25) });
                g.add(1, Panic(2.0));
                g.add(4, FollowParent::new(1.25));
                g.add(1, Revenge(20.0));
                g.add(2, Hunt { player: Some(|m, cx| !m.baby() && distance2(m.at, cx.player.at) < 100.0 && cx.others.iter().any(|o| o.species == S::PolarBear && o.baby && distance2(o.at, m.at) < 64.0)), ..Hunt::of(|_, _| false, 20) });
                g.add(4, Hunt::of(|m, s| !m.baby() && s.species == S::Fox, 10));
            }
            S::Turtle => {
                g.add(0, Panic(1.2));
                g.add(1, Breed::new(1.0));
                g.add(1, LayEgg(0));
                g.add(2, Tempt::new(1.1));
                g.add(3, ToWater);
                g.add(4, ToHome(0));
                g.add(7, Paddle { speed: 1.0, every: 60 });
            }
            S::Armadillo => {
                g.add(1, RollUp(0));
                farm(&mut g, 2.0, 1.25, 1.25);
            }
            S::Camel => {
                farm(&mut g, 4.0, 2.5, 2.5);
                g.add(5, Rest(0));
            }
            S::Bee => {
                g.add(0, Melee::new(1.4));
                g.add(1, IntoHive);
                g.add(2, Breed::new(1.0));
                g.add(3, Tempt::new(1.25));
                g.add(4, Pollinate { at: None, time: 0, wait: 0 });
                g.add(5, FollowParent::new(1.25));
                g.add(5, ToHive(0));
                g.add(8, FlyAbout { speed: 1.0, every: 10 });
                g.add(1, Revenge(16.0));
            }
            S::Allay => {
                g.add(1, Fetch);
                g.add(2, Panic(2.0));
                g.add(3, FollowOwner { near: 3.0, far: 16.0, wait: 0 });
                g.add(8, FlyAbout { speed: 1.0, every: 60 });
            }
            S::Frog => {
                g.add(1, Panic(2.0));
                g.add(2, Breed::new(1.0));
                g.add(3, Tempt::new(1.25));
                g.add(4, Lick(0));
                g.add(5, Spring::frog());
                g.add(6, Paddle { speed: 0.75, every: 60 });
                g.add(4, Hunt::of(|_, s| s.species == S::Slime && s.size == 1, 20));
            }
            S::Tadpole => {
                g.add(0, Panic(2.0));
                g.add(4, Paddle { speed: 0.5, every: 40 });
            }
            S::Axolotl => {
                g.add(0, PlayDead);
                g.add(1, Breed::new(0.2));
                g.add(2, Tempt::new(0.5));
                g.add(3, Melee::new(0.6));
                g.add(4, ToWater);
                g.add(5, FollowParent::new(0.6));
                g.add(6, Paddle { speed: 0.5, every: 30 });
                g.add(4, Hunt::of(|m, s| m.wet && s.wet && (schooling(s.species) || matches!(s.species, S::Pufferfish | S::Tadpole | S::Squid | S::GlowSquid | S::Drowned | S::Guardian | S::ElderGuardian)), 40));
            }
            S::Squid | S::GlowSquid => g.add(0, Jet),
            S::Cod | S::Salmon | S::TropicalFish | S::Pufferfish => {
                g.add(0, Panic(1.25));
                g.add(2, Avoid::new(|m, cx| danger(m, cx, 8.0, true, |_| false), 1.6, 1.4));
                g.add(4, Paddle { speed: 1.0, every: 40 });
                if s == S::Pufferfish {
                    g.add(1, Puff);
                } else {
                    g.add(5, Flock { leader: None, wait: 0 });
                }
            }
            S::Dolphin => {
                g.add(0, Breathe);
                g.add(2, SwimAlong(0));
                g.add(4, Paddle { speed: 1.0, every: 10 });
                g.add(5, DolphinJump);
                g.add(6, Melee::new(1.2));
                g.add(1, Revenge(16.0));
            }
            S::Nautilus | S::ZombieNautilus => {
                g.add(0, Panic(1.6));
                g.add(1, Breed::new(0.4));
                g.add(2, Tempt::new(1.3));
                g.add(3, Dash(0));
                g.add(4, Paddle { speed: 1.0, every: 10 });
                g.add(1, Revenge(0.0));
                if s == S::ZombieNautilus {
                    g.add(2, Hunt::player());
                }
            }
            S::Bat => {}
            S::Villager => {
                g.add(1, Avoid::new(|m, cx| danger(m, cx, 10.0, false, |s| matches!(s.species, S::Zombie | S::Husk | S::Drowned | S::Frostbite | S::ZombieVillager | S::Pillager | S::Vindicator | S::Evoker | S::Vex | S::Ravager)), 0.75, 0.75));
                g.add(1, Panic(0.75));
                g.add(3, Bed(0));
                g.add(4, Indoors);
                g.add(6, Work(0));
                g.add(7, Meet(0));
                g.add(8, Stroll::new(0.5, 80));
            }
            S::WanderingTrader => {
                g.add(1, Avoid::new(|m, cx| danger(m, cx, 12.0, false, |s| matches!(s.species, S::Zombie | S::Husk | S::Drowned | S::Frostbite | S::ZombieVillager | S::Pillager | S::Vindicator | S::Evoker | S::Vex)), 0.5, 0.5));
                g.add(1, Panic(0.5));
                g.add(8, Stroll::new(0.35, 120));
            }
            S::IronGolem => {
                g.add(1, Melee { slow: true, ..Melee::new(1.0) });
                g.add(4, Homeward(0.6));
                g.add(5, Flower(0));
                g.add(6, Stroll::new(0.6, 240));
                g.add(2, Revenge(0.0));
                g.add(3, Hunt::of(|_, s| s.species.kind().hostile() && s.species != S::Creeper && s.species != S::SulfurCube, 5));
            }
            S::Zombie | S::Husk | S::ZombieVillager => {
                g.add(3, Melee { zombie: true, ..Melee::new(1.0) });
                g.add(1, Revenge(35.0));
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(|m, s| people(m, s) || small_turtle(s), 10));
            }
            S::Frostbite => {
                g.add(1, Ranged { stops: false, ..Ranged::new(1.0, 20, 40, 16.0, ice) });
                g.add(2, Melee { zombie: true, ..Melee::new(1.0) });
                g.add(1, Revenge(35.0));
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(people, 10));
            }
            S::Drowned => {
                g.add(1, ToWater);
                g.add(2, Ranged::new(1.0, 40, 40, 10.0, trident));
                g.add(2, Melee { zombie: true, ..Melee::new(1.0) });
                g.add(5, Paddle { speed: 1.0, every: 60 });
                g.add(1, Revenge(35.0));
                // By day it leaves those alone that are not in the water.
                g.add(2, Hunt { player: Some(|_, cx| !cx.day() || cx.w.info(cx.player.at[0].floor() as i32, (cx.player.at[1] + 0.2).floor() as i32, cx.player.at[2].floor() as i32).is_some_and(|i| i.fluid)), ..Hunt::of(|m, s| people(m, s) || s.species == S::Axolotl || small_turtle(s), 10) });
            }
            S::Skeleton | S::Stray | S::Bogged | S::Parched => {
                g.add(2, FleeSun([0.0; 3]));
                g.add(3, Avoid::new(|m, cx| danger(m, cx, 6.0, false, |s| s.species == S::Wolf), 1.0, 1.2));
                g.add(4, Bow { every: if matches!(s, S::Bogged | S::Parched) { 50 } else { 20 }, ..Default::default() });
                g.add(1, Revenge(0.0));
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(|m, s| s.species == S::IronGolem && m.at[1] > 0.0 || small_turtle(s), 10));
            }
            S::Creeper => {
                g.add(2, Swell);
                g.add(3, Avoid::new(|m, cx| danger(m, cx, 6.0, false, |s| matches!(s.species, S::Cat | S::Ocelot)), 1.0, 1.2));
                g.add(4, Melee::new(1.0));
                g.add(1, Hunt::player());
                g.add(2, Revenge(0.0));
            }
            S::Spider | S::CaveSpider => {
                g.add(2, Avoid::new(|m, cx| danger(m, cx, 6.0, false, |s| s.species == S::Armadillo), 1.0, 1.2));
                g.add(3, Leap(0.4));
                g.add(4, Melee::new(1.0));
                g.add(1, Revenge(0.0));
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(|_, s| s.species == S::IronGolem, 10));
            }
            S::Enderman => {
                g.add(1, Freeze);
                g.add(2, Melee::new(1.0));
                g.add(10, LeaveBlock);
                g.add(11, TakeBlock);
                g.add(1, Stared(0));
                g.add(2, Revenge(0.0));
            }
            S::Silverfish => {
                g.add(4, Melee::new(1.0));
                g.add(5, Burrow);
                g.add(1, Revenge(16.0));
                g.add(2, Hunt::player());
            }
            S::Slime => {
                g.add(1, CubeFloat);
                g.add(2, CubeAttack(0));
                g.add(4, CubeTurn(0));
                g.add(5, CubeHop);
                g.add(1, Hunt { player: Some(|m, cx| (cx.player.at[1] - m.at[1]).abs() <= 4.0), ..Hunt::of(|_, s| s.species == S::IronGolem, 10) });
            }
            S::SulfurCube => {
                g.add(1, CubeFloat);
                g.add(3, CubeTempt);
                g.add(4, CubeTurn(0));
                g.add(5, CubeHop);
            }
            S::Witch => {
                g.add(2, Ranged::new(1.0, 60, 60, 10.0, potion));
                g.add(1, Revenge(0.0));
                g.add(2, Hunt::player());
            }
            S::Phantom => {
                g.add(1, Strategy(0));
                g.add(2, Sweep);
                g.add(3, Circle::default());
                g.add(1, Hunt { scan: true, ..Hunt::player() });
            }
            S::Guardian | S::ElderGuardian => {
                g.add(4, Beam(0));
                g.add(7, Paddle { speed: 1.0, every: if s == S::Guardian { 80 } else { 400 } });
                g.add(1, Hunt { player: Some(|m, cx| distance2(m.at, cx.player.at) > 9.0), ..Hunt::of(|m, s| matches!(s.species, S::Squid | S::GlowSquid | S::Axolotl) && distance2(m.at, s.at) > 9.0, 10) });
            }
            S::Pillager => {
                g.add(3, Crossbow { wait: 0, seen: 0 });
                g.add(8, Stroll::new(0.6, 120));
                g.add(1, Revenge(20.0));
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(people, 10));
            }
            S::Vindicator => {
                g.add(5, Melee::new(1.0));
                g.add(8, Stroll::new(0.6, 120));
                g.add(1, Revenge(20.0));
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(people, 10));
            }
            S::Evoker => {
                g.add(1, Casting);
                g.add(2, Avoid::new(|m, cx| danger(m, cx, 8.0, true, |_| false), 0.6, 1.0));
                g.add(4, Spell { fangs: false, next: 0 });
                g.add(5, Spell { fangs: true, next: 0 });
                g.add(8, Stroll::new(0.6, 120));
                g.add(1, Revenge(20.0));
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(people, 10));
            }
            S::Vex => {
                g.add(4, VexCharge);
                g.add(8, VexDrift);
                g.add(1, Revenge(0.0));
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(people, 10));
            }
            S::Ravager => {
                g.add(4, Melee { slow: true, ..Melee::new(1.0) });
                g.add(5, Stroll::new(0.4, 120));
                g.add(2, Revenge(0.0));
                g.add(3, Hunt::player());
                g.add(4, Hunt::of(people, 10));
            }
            S::Warden => {
                g.add(1, SonicBoom(200));
                g.add(2, Melee { slow: true, ..Melee::new(1.2) });
                g.add(3, Listen(0));
                g.add(5, Stroll::new(0.5, 120));
            }
            S::Breeze => {
                g.add(2, BreezeFight { wait: 20, act: 0, land: 0 });
                g.add(5, Stroll::new(0.6, 120));
                g.add(1, Revenge(0.0));
                g.add(2, Hunt { player: Some(|_, _| true), ..Hunt::of(|_, s| s.species == S::IronGolem, 10) });
            }
            S::Creaking => {
                g.add(1, Melee { slow: true, ..Melee::new(1.0) });
                g.add(5, Stroll::new(0.3, 120));
            }
        }
        // What nearly all do.
        let walks = matches!(s.kind().goes, Goes::Walk | Goes::Hop);
        if walks || s == S::Parrot {
            g.add(0, Float);
        }
        if walks && !g.all.iter().any(|h| h.goal.strolls()) {
            g.add(if s.kind().hostile() { 7 } else { 14 }, Stroll::new(match s {
                S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse | S::Llama | S::TraderLlama => 0.7,
                S::Rabbit => 0.6,
                S::Spider | S::CaveSpider | S::Creeper | S::Cat | S::Ocelot => 0.8,
                _ => 1.0,
            }, 120));
        }
        match s {
            S::Squid | S::GlowSquid | S::Cod | S::Salmon | S::TropicalFish | S::Pufferfish | S::Tadpole | S::Bat | S::Phantom | S::Slime | S::SulfurCube | S::Creaking | S::Rabbit | S::Cat | S::Ocelot => {
                if matches!(s, S::Rabbit | S::Cat | S::Ocelot) {
                    g.add(15, LookAtPlayer::new(10.0));
                }
            }
            S::Fox => look(&mut g, 15, 24.0),
            S::Zombie | S::Husk | S::Drowned | S::Frostbite | S::ZombieVillager | S::Skeleton | S::Stray | S::Bogged | S::Parched | S::Creeper | S::Spider | S::CaveSpider | S::Enderman | S::Witch | S::Guardian | S::ElderGuardian | S::Wolf | S::Turtle | S::Parrot => look(&mut g, 15, 8.0),
            _ => look(&mut g, 15, 6.0),
        }
        g
    }
}

// What only some want.

/// Looks about for a block at `n` places within `h` and `v`, as good as a search and spread over many ticks.
fn probe(m: &mut Mob, cx: &Cx, h: i32, v: i32, n: i32, is: impl Fn(&str) -> bool) -> Option<[i32; 3]> {
    let from = m.at.map(|v| v.floor() as i32);
    (0..n).find_map(|_| {
        let p = [from[0] + m.random.int(2 * h + 1) - h, from[1] + m.random.int(2 * v + 1) - v, from[2] + m.random.int(2 * h + 1) - h];
        is(cx.block(p)).then_some(p)
    })
}
fn middle(p: [i32; 3]) -> [f64; 3] {
    [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5]
}
/// Goals that go on for some ticks: the number is how many are left.
macro_rules! lasting {
    ($name:ident, $flags:expr) => {
        #[derive(Clone, Debug)]
        struct $name(i32);
        impl $name {
            const FLAGS: u8 = $flags;
        }
    };
}

/// `LlamaFollowCaravanGoal`: trader llamas keep to the trader, one behind the other.
#[derive(Clone, Debug)]
struct Caravan(Option<u32>);
impl Goal for Caravan {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.species != Species::TraderLlama {
            return false;
        }
        self.0 = cx.nearest(m, 20.0, |o| o.species == Species::WanderingTrader).filter(|o| distance2(m.at, o.at) > 9.0).map(|o| o.id);
        self.0.is_some()
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(o) = cx.others.iter().find(|o| Some(o.id) == self.0) {
            m.go_to(cx, o.at, 2, 1.6);
        }
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
}
/// `RandomStandGoal`: a horse rears.
#[derive(Clone, Debug)]
struct Rear(i32);
impl Goal for Rear {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.baby() && m.on_ground && m.random.int(4000) == 0
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 = 10;
        m.count[1] = 20;
        let name = match m.species {
            Species::Donkey => "entity.donkey.angry",
            Species::Mule => "entity.mule.angry",
            _ => "entity.horse.angry",
        };
        m.say(name, cx.events);
    }
    fn tick(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 -= 1;
    }
}

// Foxes.

/// `Fox.FaceplantGoal`: its head is in the snow for a moment.
#[derive(Clone, Debug)]
struct Planted(i32);
impl Goal for Planted {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.is(flag::PLANTED)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.is(flag::PLANTED) && self.0 > 0
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = reduced(40);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::PLANTED, false);
    }
    fn tick(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 -= 1;
    }
}
fn wary_prey(m: &Mob, cx: &Cx) -> Option<Foe> {
    let f = m.foe.and_then(|w| cx.foe(w))?;
    let Who::Mob(id) = f.who else { return None };
    cx.others.iter().any(|o| o.id == id && matches!(o.species, Species::Chicken | Species::Rabbit)).then_some(f)
}
/// `Fox.StalkPreyGoal`: creeps up on it.
#[derive(Clone, Debug)]
struct Stalk;
impl Goal for Stalk {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        !m.is(flag::SLEEP | flag::POUNCE) && wary_prey(m, cx).is_some_and(|f| distance2(m.at, f.at) > 36.0)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::SIT | flag::PLANTED, false);
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(f) = wary_prey(m, cx) {
            m.set(flag::CROUCH, true);
            m.stop();
            m.look_at(f.eye, 10.0, 40.0);
        } else {
            m.set(flag::CROUCH, false);
        }
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(f) = wary_prey(m, cx) {
            m.look_at(f.eye, 10.0, 40.0);
            m.go_to(cx, f.at, 1, 1.5);
        }
    }
}
/// `Fox.FoxPounceGoal`.
#[derive(Clone, Debug)]
struct Pounce;
impl Goal for Pounce {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // Crouched as low as it goes.
        m.is(flag::CROUCH) && m.v[1] >= 2.9 && m.on_ground && wary_prey(m, cx).is_some_and(|f| distance2(m.at, f.at) <= 49.0)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some() && !m.on_ground
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = wary_prey(m, cx) else { return };
        m.set(flag::CROUCH, false);
        m.set(flag::POUNCE, true);
        let d: [f64; 3] = std::array::from_fn(|i| f.at[i] - m.at[i]);
        let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-3);
        m.velocity = [m.velocity[0] + (d[0] / l * 0.8) as f32, m.velocity[1] + 0.9, m.velocity[2] + (d[2] / l * 0.8) as f32];
        m.on_ground = false;
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::POUNCE | flag::CROUCH, false);
        m.v[1] = 0.0;
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let v = m.velocity;
        m.pitch = (v[1].signum() * v[1].abs().min(1.0).acos().abs()).to_degrees() * if v[1] > 0.0 { -1.0 } else { 0.5 };
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.look_at(f.eye, 60.0, 30.0);
        if touches(m, &f, 1.0) {
            strike(m, &f, cx);
        } else if v[1] < 0.0 {
            let p = [m.at[0], m.at[1] - 0.2, m.at[2]].map(|v| v.floor() as i32);
            if cx.block(p).starts_with("snow") {
                m.pitch = 60.0;
                m.foe = None;
                m.set(flag::PLANTED, true);
            }
        }
    }
}
/// `Fox.SeekShelterGoal`: out of thunder, and into the shade by day.
#[derive(Clone, Debug)]
struct Shelter;
impl Goal for Shelter {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.is(flag::SLEEP) || m.foe.is_some() || m.random.int(20) != 0 {
            return false;
        }
        let p = m.at.map(|v| v.floor() as i32);
        let open = |p: [i32; 3]| cx.w.light(p[0], p[1], p[2]).0 == 15;
        if !(cx.thunder || cx.day()) || !open(p) {
            return false;
        }
        let to = (0..10).find_map(|_| {
            let q = [p[0] + m.random.int(20) - 10, p[1] + m.random.int(6) - 3, p[2] + m.random.int(20) - 10];
            (!open(q) && path::kind(cx.w, q[0], q[1], q[2]) == path::Kind::Walkable).then(|| middle(q))
        });
        to.is_some_and(|to| m.go_to(cx, to, 0, 1.25))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}
/// `Fox.SleepGoal`: by day where the sky does not see it, and nobody is near.
#[derive(Clone, Debug)]
struct FoxSleep(i32);
impl FoxSleep {
    fn may(m: &Mob, cx: &Cx) -> bool {
        let p = m.at.map(|v| v.floor() as i32);
        cx.day() && cx.w.light(p[0], p[1], p[2]).0 < 15 && !m.frightened() && m.foe.is_none() && danger(m, cx, 12.0, !cx.player.sneaks, |s| s.species.kind().hostile() || matches!(s.species, Species::Wolf | Species::PolarBear)).is_none()
    }
}
impl Goal for FoxSleep {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.ahead != 0.0 || m.wet {
            return false;
        }
        if self.0 > 0 {
            self.0 -= 1;
            return false;
        }
        Self::may(m, cx)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        Self::may(m, cx)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::SIT | flag::CROUCH, false);
        m.set(flag::SLEEP, true);
        m.stop();
        m.moving = Move::Wait;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::SLEEP, false);
        self.0 = m.random.int(70);
    }
}
/// `Fox.PerchAndSearchGoal`.
#[derive(Clone, Debug)]
struct FoxSit(i32);
impl Goal for FoxSit {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.frightened() && m.random.float() < 0.02 && !m.is(flag::SLEEP | flag::POUNCE | flag::CROUCH) && m.foe.is_none() && m.idle_nav()
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && m.foe.is_none() && !m.frightened()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(80 + m.random.int(100));
        m.set(flag::SIT, true);
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::SIT, false);
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 -= 1;
        if self.0 % 40 == 0 {
            let a = m.random.float() * TAU;
            let e = m.eye();
            m.look_at([e[0] + a.cos() as f64 * 9.0, e[1], e[2] + a.sin() as f64 * 9.0], 10.0, 40.0);
        }
    }
}
/// `Fox.FoxSearchForItemsGoal`: food that lies about is carried off, and eaten in time.
#[derive(Clone, Debug)]
struct SeekFood;
impl Goal for SeekFood {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.held.is_none() && m.foe.is_none() && !m.is(flag::SLEEP) && m.random.int(reduced(10)) == 0 && cx.lying.iter().any(|l| distance2(l.at, m.at) < 64.0)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.held.is_none() && !m.idle_nav()
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        grab(m, cx, 1.2, |_| true);
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        grab(m, cx, 1.2, |_| true);
    }
}
/// Goes for the nearest thing on the ground and takes one of it.
fn grab(m: &mut Mob, cx: &mut Cx, speed: f32, is: impl Fn(Thing) -> bool) -> bool {
    let near = cx.lying.iter().filter(|l| is(l.item)).map(|l| (distance2(l.at, m.at), l)).min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((d, l)) = near.filter(|n| n.0 < 32.0 * 32.0) else { return false };
    if d < 1.4 {
        m.held = Some(l.item);
        cx.events.push(Event::Take { by: m.id, at: l.at });
        m.stop();
        true
    } else {
        m.go_to(cx, l.at, 0, speed)
    }
}

// Those one can tame.

/// `SitWhenOrderedToGoal`.
#[derive(Clone, Debug)]
struct Sit;
impl Goal for Sit {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.is(flag::TAME) && m.is(flag::SIT) && !m.wet && m.on_ground
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        m.foe = None;
    }
}
/// `FollowOwnerGoal`: it comes along, and stands beside one all at once when it is left too far behind.
#[derive(Clone, Debug)]
struct FollowOwner {
    near: f64,
    far: f64,
    wait: i32,
}
impl Goal for FollowOwner {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.is(flag::TAME) && !m.is(flag::SIT) && cx.player.alive && distance2(m.at, cx.player.at) > self.far * self.far
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        !m.is(flag::SIT) && distance2(m.at, cx.player.at) > self.near * self.near
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.look_at(cx.player.eye, 10.0, 40.0);
        self.wait -= 1;
        if self.wait > 0 {
            return;
        }
        self.wait = reduced(10);
        if distance2(m.at, cx.player.at) >= 144.0 {
            let to = cx.player.at.map(|v| v.floor() as i32);
            for _ in 0..10 {
                let p = [to[0] + m.random.int(7) - 3, to[1] + m.random.int(3) - 1, to[2] + m.random.int(7) - 3];
                if ((p[0] - to[0]).abs() >= 2 || (p[2] - to[2]).abs() >= 2) && path::kind(cx.w, p[0], p[1], p[2]) == path::Kind::Walkable && path::kind(cx.w, p[0], p[1] + 1, p[2]) == path::Kind::Open {
                    m.at = middle(p);
                    m.velocity = [0.0; 3];
                    return m.stop();
                }
            }
        }
        m.go_to(cx, cx.player.at, 1, 1.0);
    }
}
/// `BegGoal`: a wolf tilts its head at one who has a bone or meat.
#[derive(Clone, Debug)]
struct Beg(i32);
impl Goal for Beg {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        cx.player.alive && distance2(m.at, cx.player.at) < 64.0 && cx.player.holds.is_some_and(|t| t.name() == "bone" && !m.is(flag::TAME) || m.eats(t) && m.is(flag::TAME))
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 > 0 && self.can_use(m, cx)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(40 + m.random.int(40));
        m.set(flag::EATS, true);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::EATS, false);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.look_at(cx.player.eye, 10.0, 40.0);
        self.0 -= 1;
    }
}
/// `CatLieOnBedGoal` and `CatSitOnBlockGoal`: beds, chests and lit furnaces are for cats.
#[derive(Clone, Debug)]
struct CatNap(i32);
impl Goal for CatNap {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !m.is(flag::TAME) || m.is(flag::SIT) || m.random.int(20) != 0 {
            return false;
        }
        let Some(p) = probe(m, cx, 8, 2, 24, |n| n.ends_with("_bed") || matches!(n, "chest" | "furnace")) else { return false };
        m.home = Some([p[0], p[1] + 1, p[2]]);
        m.go_to(cx, middle([p[0], p[1] + 1, p[2]]), 1, 1.1)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && !m.is(flag::SIT)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = 600;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::REST, false);
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 -= 1;
        let there = m.home.is_some_and(|h| distance2(m.at, middle(h)) < 1.5);
        m.set(flag::REST, there);
        if m.idle_nav() && !there {
            self.0 = 0;
        }
    }
}

// Pandas.

lasting!(PandaSit, MOVE);
impl Goal for PandaSit {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // Bamboo that lies about, or just so.
        if m.baby() || m.wet || m.count[1] > 0 || m.count[2] > 0 || m.foe.is_some() {
            return false;
        }
        if m.held.is_none() && cx.lying.iter().any(|l| l.item.name() == "bamboo" && distance2(l.at, m.at) < 36.0) {
            return grab(m, cx, 1.0, |t| t.name() == "bamboo") && m.held.is_some();
        }
        m.random.int(reduced(400)) == 1
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && !m.wet && !m.frightened()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(100 + m.random.int(200));
        m.set(flag::SIT, true);
        m.set(flag::EATS, m.held.is_some());
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::SIT | flag::EATS, false);
        m.held = None;
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        if m.is(flag::EATS) && self.0 % 5 == 0 {
            m.say("entity.panda.eat", cx.events);
        }
    }
}
lasting!(PandaBack, MOVE);
impl Goal for PandaBack {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        // The lazy ones.
        m.look == 1 && !m.wet && m.foe.is_none() && m.random.int(reduced(400)) == 1
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && !m.wet && !m.frightened()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(400 + m.random.int(400));
        m.set(flag::REST, true);
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::REST, false);
    }
    fn tick(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 -= 1;
    }
}
#[derive(Clone, Debug)]
struct PandaSneeze;
impl Goal for PandaSneeze {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.baby() && m.count[0] == 0 && m.random.int(reduced(if m.look == 5 { 500 } else { 6000 })) == 1
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.count[0] = 1;
        m.say("entity.panda.pre_sneeze", cx.events);
    }
}
#[derive(Clone, Debug)]
struct PandaRoll;
impl Goal for PandaRoll {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        (m.baby() || m.look == 3) && m.on_ground && m.count[1] == 0 && !m.is(flag::SIT | flag::REST) && m.random.int(reduced(if m.look == 3 { 60 } else { 500 })) == 1
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.count[1] > 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.count[1] = 1;
        m.stop();
    }
}

// Of the water.

/// Those of both elements go back to the water when they have been on land for long.
#[derive(Clone, Debug)]
struct ToWater;
impl Goal for ToWater {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let due = match m.species {
            Species::Turtle => !m.is(flag::EGG) && (m.baby() || m.random.int(reduced(200)) == 0),
            Species::Drowned => cx.day(),
            _ => m.random.int(reduced(40)) == 0,
        };
        if m.wet || !due {
            return false;
        }
        let Some(p) = probe(m, cx, if m.species == Species::Turtle { 20 } else { 10 }, 4, 32, |n| n == "water") else { return false };
        m.go_to(cx, middle(p), 1, 1.0)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.wet && !m.idle_nav()
    }
}
// `Turtle.TurtleGoHomeGoal`: back to where it was hatched, with eggs always.
lasting!(ToHome, MOVE);
impl Goal for ToHome {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.baby() && m.home.is_some_and(|h| distance2(m.at, middle(h)) > 16.0) && (m.is(flag::EGG) || m.random.int(reduced(700)) == 0)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && m.home.is_some_and(|h| distance2(m.at, middle(h)) > 9.0)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = reduced(600);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        if m.idle_nav()
            && let Some(h) = m.home
        {
            m.go_to(cx, middle(h), 1, 1.0);
        }
    }
}
// `Turtle.TurtleLayEggGoal`, and for frogs their spawn on the water.
lasting!(LayEgg, MOVE | JUMP);
impl Goal for LayEgg {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let p = m.at.map(|v| (v + 0.01).floor() as i32);
        m.is(flag::EGG) && m.on_ground && !m.wet && m.home.is_none_or(|h| distance2(m.at, middle(h)) < 81.0) && cx.block([p[0], p[1] - 1, p[2]]).ends_with("sand") && cx.w.block(p[0], p[1], p[2]) == Some(0)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && !m.wet
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(200);
        m.set(flag::LAYING, true);
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::LAYING, false);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        if self.0 == 0 {
            m.set(flag::EGG, false);
            let at = m.at.map(|v| (v + 0.01).floor() as i32);
            cx.events.push(Event::Put { at, name: format!("turtle_egg[eggs={},hatch=0]", 1 + m.random.int(4)), loud: false });
            m.say("entity.turtle.lay_egg", cx.events);
        }
    }
}
/// `Axolotl`'s way of playing dead: it heals while its foes look elsewhere.
#[derive(Clone, Debug)]
struct PlayDead;
impl Goal for PlayDead {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.count[0] > 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        m.foe = None;
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        m.moving = Move::Wait;
    }
}
/// `Squid.SquidRandomMovementGoal` and `SquidFleeGoal`: `aim` is the way it pushes itself.
#[derive(Clone, Debug)]
struct Jet;
impl Goal for Jet {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if m.age - m.hurt_at < 100
            && let Some(f) = m.struck.and_then(|s| cx.foe(s))
        {
            let d: [f64; 3] = std::array::from_fn(|i| m.at[i] - f.at[i]);
            let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(0.1);
            let much = if l > 5.0 { (3.0 - (l - 5.0) / 5.0).max(0.0) } else { 3.0 };
            m.aim = d.map(|v| v / l * much / 20.0);
        } else if m.random.int(reduced(50)) == 0 || !m.wet || m.aim == [0.0; 3] || m.aim.iter().any(|v| v.abs() > 1.0) {
            let a = m.random.float() * TAU;
            m.aim = [(a.cos() * 0.2) as f64, (-0.1 + m.random.float() * 0.2) as f64, (a.sin() * 0.2) as f64];
        }
    }
}
/// `Pufferfish.PufferfishPuffGoal`.
#[derive(Clone, Debug)]
struct Puff;
impl Goal for Puff {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        danger(m, cx, 2.8, true, |s| !matches!(s.species.kind().class, super::Class::Fish | super::Class::Water | super::Class::Cave) && s.species != Species::Turtle).is_some()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        (m.count[0], m.count[1]) = (1, 0);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.count[0] = 0;
    }
}
/// `FollowFlockLeaderGoal`.
#[derive(Clone, Debug)]
struct Flock {
    leader: Option<u32>,
    wait: i32,
}
impl Goal for Flock {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.wait > 0 {
            self.wait -= 1;
            return false;
        }
        self.wait = reduced(200 + m.random.int(200) % 20);
        // The oldest of those near leads.
        self.leader = cx.others.iter().filter(|o| o.species == m.species && o.id < m.id && distance2(o.at, m.at) < 64.0).map(|o| o.id).min();
        self.leader.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        cx.others.iter().any(|o| Some(o.id) == self.leader && distance2(o.at, m.at) <= 121.0)
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.wait -= 1;
        if self.wait <= 0 {
            self.wait = reduced(10);
            if let Some(o) = cx.others.iter().find(|o| Some(o.id) == self.leader) {
                m.go_to(cx, o.at, 1, 1.0);
            }
        }
    }
}
/// `BreathAirGoal`: dolphins come up in time.
#[derive(Clone, Debug)]
struct Breathe;
impl Goal for Breathe {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.air < 140
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        m.moving = Move::Wait;
        if m.wet {
            m.velocity[1] += 0.05;
        }
    }
}
// `Dolphin.DolphinSwimWithPlayerGoal`.
lasting!(SwimAlong, MOVE | LOOK);
impl Goal for SwimAlong {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let p = cx.player;
        let wet = cx.w.info(p.at[0].floor() as i32, (p.at[1] + 0.4).floor() as i32, p.at[2].floor() as i32).is_some_and(|i| i.fluid);
        p.alive && wet && m.wet && distance2(m.at, p.at) < 100.0 && p.velocity[0].hypot(p.velocity[2]) > 0.08
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.can_use(m, cx) || distance2(m.at, cx.player.at) < 256.0 && self.0 > 0
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = 40;
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        m.look_at(cx.player.eye, 30.0, 40.0);
        if distance2(m.at, cx.player.at) < 6.25 {
            m.stop();
        } else {
            m.go_to(cx, cx.player.at, 1, 4.0);
        }
    }
}
/// `DolphinJumpGoal`.
#[derive(Clone, Debug)]
struct DolphinJump;
impl Goal for DolphinJump {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.int(reduced(10)) != 0 || !m.wet {
            return false;
        }
        let (s, c) = m.yaw.to_radians().sin_cos();
        let y = m.at[1].floor() as i32;
        [0, 1, 4, 5, 6, 7].into_iter().all(|d| {
            let (x, z) = ((m.at[0] - s as f64 * d as f64).floor() as i32, (m.at[2] + c as f64 * d as f64).floor() as i32);
            cx.block([x, y, z]) == "water" && cx.w.block(x, y + 1, z) == Some(0) && cx.w.block(x, y + 2, z) == Some(0)
        })
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !(m.on_ground || m.wet && m.velocity[1].abs() < 0.03 && m.pitch.abs() < 10.0)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let (s, c) = m.yaw.to_radians().sin_cos();
        m.velocity = [m.velocity[0] - s * 0.6, m.velocity[1] + 0.7, m.velocity[2] + c * 0.6];
        m.stop();
        m.say("entity.dolphin.jump", cx.events);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.pitch = 0.0;
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        let v = m.velocity;
        m.pitch = -v[1].atan2(v[0].hypot(v[2])).to_degrees();
    }
}
// `Nautilus`' dash at its foe.
lasting!(Dash, MOVE);
impl Goal for Dash {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 = (self.0 - 1).max(0);
        self.0 == 0 && m.wet && m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(m.at, f.at) < 144.0 && m.sees(cx.w, &f))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 80 && m.foe.is_some()
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 = reduced(200);
        if let Some(f) = m.foe.and_then(|w| cx.foe(w)) {
            let d: [f64; 3] = std::array::from_fn(|i| f.at[i] - m.at[i]);
            let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(0.1);
            m.velocity = d.map(|v| (v / l * 0.9) as f32);
            m.yaw = facing(m.at, f.at).0;
            m.say(if m.species == Species::Nautilus { "entity.nautilus.dash" } else { "entity.zombie_nautilus.dash" }, cx.events);
        }
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        if let Some(f) = m.foe.and_then(|w| cx.foe(w))
            && touches(m, &f, 0.4)
        {
            strike(m, &f, cx);
            self.0 = 80;
        }
    }
}

// Of the land.

// `Armadillo.ArmadilloAi`: it rolls up while something frightening is near.
lasting!(RollUp, MOVE | LOOK | JUMP);
impl RollUp {
    fn scared(m: &Mob, cx: &Cx) -> bool {
        let p = cx.player;
        let fast = p.hunted && p.alive && !p.sneaks && p.velocity[0].hypot(p.velocity[2]) > 0.24;
        !m.wet && danger(m, cx, 7.0, fast, |s| s.species.kind().undead).is_some()
    }
}
impl Goal for RollUp {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.on_ground && (m.age - m.hurt_at < 20 && m.struck.is_some() || m.random.int(5) == 0 && Self::scared(m, cx))
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 = reduced(80);
        m.stop();
        (m.clock[0], m.clock[2]) = (i32::MIN, i32::MIN);
        m.play(1, true);
        m.count[0] = 10;
        m.say("entity.armadillo.roll", cx.events);
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.set(flag::SHELL, false);
        (m.clock[1], m.clock[2]) = (i32::MIN, i32::MIN);
        m.play(0, true);
        m.say("entity.armadillo.unroll_finish", cx.events);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        m.set(flag::SHELL, true);
        if m.random.int(10) == 0 && Self::scared(m, cx) {
            self.0 = self.0.max(reduced(80));
        } else if self.0 == reduced(60) {
            m.play(2, true);
            m.say("entity.armadillo.peek", cx.events);
        }
    }
}
// `CamelAi.RandomSitting`.
lasting!(Rest, MOVE | JUMP);
impl Goal for Rest {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 = (self.0 - 1).max(0);
        self.0 == 0 && m.on_ground && !m.wet && m.random.int(400) == 0
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && !m.frightened()
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 = reduced(400 + m.random.int(800));
        m.set(flag::SIT, true);
        m.stop();
        m.clock[2] = i32::MIN;
        m.play(0, true);
        m.say("entity.camel.sit", cx.events);
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.set(flag::SIT, false);
        (m.clock[0], m.clock[1]) = (i32::MIN, i32::MIN);
        m.play(2, true);
        m.say("entity.camel.stand", cx.events);
        self.0 = 400;
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 -= 1;
        if m.clock[0] != i32::MIN && m.age - m.clock[0] > 40 {
            m.clock[0] = i32::MIN;
            m.play(1, true);
        }
    }
}
/// `RamTarget`: a goat lowers its head and runs at whatever stands there.
#[derive(Clone, Debug, Default)]
struct Ram {
    wait: i32,
    time: i32,
    to: [f64; 3],
    who: Option<Who>,
}
impl Goal for Ram {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.wait -= 1;
        if self.wait > 0 || m.baby() || !m.on_ground {
            return false;
        }
        self.wait = reduced(if m.is(flag::SCREAMS) { 100 + m.random.int(200) } else { 600 + m.random.int(5400) });
        let player = (cx.player.alive && cx.player.hunted && (16.0..49.0).contains(&distance2(m.at, cx.player.at))).then_some(Who::Player);
        self.who = player.or_else(|| cx.nearest(m, 7.0, |s| s.species != Species::Goat && !s.baby && distance2(m.at, s.at) > 16.0).map(|s| Who::Mob(s.id)));
        self.who.and_then(|w| cx.foe(w)).is_some_and(|f| m.sees(cx.w, &f))
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.time > 0
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.time = 60;
        m.stop();
        m.say(if m.is(flag::SCREAMS) { "entity.goat.screaming.prepare_ram" } else { "entity.goat.prepare_ram" }, cx.events);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::CROUCH, false);
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.time -= 1;
        m.set(flag::CROUCH, true);
        let Some(f) = self.who.and_then(|w| cx.foe(w)) else {
            self.time = 0;
            return;
        };
        if self.time > 40 {
            m.look_at(f.eye, 30.0, 30.0);
            m.yaw = super::toward(m.yaw, facing(m.at, f.at).0, 30.0);
            let d = [f.at[0] - m.at[0], f.at[2] - m.at[2]];
            let l = d[0].hypot(d[1]).max(0.1);
            self.to = [f.at[0] + d[0] / l * 2.0, f.at[1], f.at[2] + d[1] / l * 2.0];
            return;
        }
        (m.moving, m.speed) = (Move::To(self.to), 3.0);
        if touches(m, &f, 0.3) {
            strike(m, &f, cx);
            m.say(if m.is(flag::SCREAMS) { "entity.goat.screaming.ram_impact" } else { "entity.goat.ram_impact" }, cx.events);
            self.time = 0;
        } else if m.bumped {
            // Hard blocks cost it a horn.
            let (s, c) = m.yaw.to_radians().sin_cos();
            let p = [m.at[0] - s as f64, m.at[1], m.at[2] + c as f64].map(|v| v.floor() as i32);
            let n = cx.block(p);
            if ["_log", "stone", "packed_ice", "_ore", "deepslate"].iter().any(|k| n.contains(k)) && !m.is(flag::LEFT_LOST & flag::RIGHT_LOST) {
                let lost = if m.is(flag::LEFT_LOST) { flag::RIGHT_LOST } else { flag::LEFT_LOST };
                if !m.is(lost) {
                    m.set(lost, true);
                    cx.events.push(Event::Drop { name: "goat_horn", count: 1, at: m.at });
                    m.say("entity.goat.horn_break", cx.events);
                }
            }
            self.time = 0;
        } else if distance2(m.at, self.to) < 0.5 {
            self.time = 0;
        }
    }
}
/// `LongJumpToRandomPos`: goats leap from ledge to ledge, frogs to lily pads.
#[derive(Clone, Debug)]
struct Spring {
    wait: i32,
    time: i32,
    velocity: [f32; 3],
}
impl Spring {
    fn goat() -> Self {
        Self { wait: 300, time: 0, velocity: [0.0; 3] }
    }
    fn frog() -> Self {
        Self { wait: 50, time: 0, velocity: [0.0; 3] }
    }
}
impl Goal for Spring {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.wait -= 1;
        if self.wait > 0 || !m.on_ground || m.wet || m.foe.is_some() {
            return false;
        }
        let frog = m.species == Species::Frog;
        self.wait = reduced(if frog { 100 + m.random.int(40) } else { 600 + m.random.int(600) });
        let (h, v, most) = if frog { (4, 2, 0.35 * 3.0) } else { (5, 5, 1.5) };
        let from = m.at.map(|v| v.floor() as i32);
        let mut to = None;
        for _ in 0..20 {
            let p = [from[0] + m.random.int(2 * h + 1) - h, from[1] + m.random.int(2 * v + 1) - v, from[2] + m.random.int(2 * h + 1) - h];
            let far = (p[0] - from[0]).abs().max((p[2] - from[2]).abs()) >= 2;
            if far && path::kind(cx.w, p[0], p[1], p[2]) == path::Kind::Walkable && (!frog || m.random.int(3) != 0 || cx.block([p[0], p[1] - 1, p[2]]) == "lily_pad") {
                to = Some(p);
                break;
            }
        }
        let Some(p) = to else { return false };
        // The throw that gets there, at sixty degrees or so.
        let d = [(p[0] - from[0]) as f32, (p[1] - from[1]) as f32, (p[2] - from[2]) as f32];
        let flat = d[0].hypot(d[2]);
        let ticks = (flat * 1.6 + d[1].max(0.0) * 1.5 + 6.0).min(30.0);
        let along = flat / ticks * 1.35;
        let rise = d[1] / ticks + 0.04 * ticks;
        if along.hypot(rise) > most {
            return false;
        }
        self.velocity = [d[0] / flat * along, rise, d[2] / flat * along];
        true
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.time > 0 && !(self.time < 60 && m.on_ground)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.time = 80;
        m.stop();
        let v = self.velocity;
        m.yaw = v[2].atan2(v[0]).to_degrees() - 90.0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.species == Species::Frog {
            m.play(0, false);
        }
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.time -= 1;
        if self.time == 70 {
            m.velocity = self.velocity;
            m.on_ground = false;
            let frog = m.species == Species::Frog;
            if frog {
                m.play(0, true);
            }
            m.say(if frog { "entity.frog.long_jump" } else if m.is(flag::SCREAMS) { "entity.goat.screaming.long_jump" } else { "entity.goat.long_jump" }, cx.events);
        } else if self.time < 70 && !m.on_ground {
            // Nothing holds it back on its way.
            (m.velocity[0], m.velocity[2]) = (self.velocity[0], self.velocity[2]);
        }
    }
}
// `ShootTongue`.
lasting!(Lick, MOVE | LOOK);
impl Goal for Lick {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some()
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.play(2, false);
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.look_at(f.eye, 30.0, 40.0);
        if self.0 > 0 {
            self.0 -= 1;
            if self.0 == 3 {
                cx.events.push(Event::Hurt { who: f.who, damage: 10.0, from: m.at, by: m.id, ill: None, push: 0.0 });
                m.say("entity.frog.eat", cx.events);
            }
        } else if distance2(m.at, f.at) < 9.0 {
            self.0 = 5;
            m.clock[2] = m.age;
            m.say("entity.frog.tongue", cx.events);
            m.stop();
        } else {
            m.go_to(cx, f.at, 1, 2.0);
        }
    }
}

// Bees and allays.

fn heads_home(m: &Mob, cx: &Cx) -> bool {
    m.count[3] <= 0 && !m.is(flag::STUNG) && m.foe.is_none() && (m.is(flag::NECTAR) || !cx.day() || cx.rain)
}
fn hive(n: &str) -> bool {
    matches!(n, "bee_nest" | "beehive")
}
/// `Bee.BeeEnterHiveGoal`.
#[derive(Clone, Debug)]
struct IntoHive;
impl Goal for IntoHive {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(h) = m.home.filter(|_| heads_home(m, cx)) else { return false };
        distance2(m.at, h.map(|v| v as f64 + 0.5)) < 4.0 && hive(cx.block(h))
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(at) = m.home {
            cx.events.push(Event::Hive { by: m.id, at });
        }
    }
}
// `Bee.BeeLocateHiveGoal` and `BeeGoToHiveGoal`.
lasting!(ToHive, MOVE);
impl Goal for ToHive {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 = (self.0 - 1).max(0);
        if m.home.is_none_or(|h| !hive(cx.block(h)) && cx.w.block(h[0], h[1], h[2]).is_some()) {
            m.home = probe(m, cx, 16, 8, 24, hive);
        }
        self.0 == 0 && m.home.is_some() && heads_home(m, cx)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 < 600 && m.home.is_some() && heads_home(m, cx)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = if self.0 >= 600 { 100 } else { 0 };
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 += 1;
        if m.idle_nav()
            && let Some(h) = m.home
        {
            // Where the hive opens there is room; it stands beside the block, not in it.
            let to = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [-1, 0, 0], [0, -1, 0]].map(|d| [h[0] + d[0], h[1] + d[1], h[2] + d[2]]).into_iter().find(|p| cx.w.block(p[0], p[1], p[2]) == Some(0));
            m.go_to(cx, middle(to.unwrap_or(h)), 1, 1.0);
        }
    }
}
/// `Bee.BeePollinateGoal`: hovers over a flower until it has its nectar.
#[derive(Clone, Debug)]
struct Pollinate {
    at: Option<[i32; 3]>,
    time: i32,
    wait: i32,
}
impl Goal for Pollinate {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.wait = (self.wait - 1).max(0);
        if self.wait > 0 || m.is(flag::NECTAR | flag::STUNG) || cx.rain || !cx.day() || m.foe.is_some() {
            return false;
        }
        self.at = probe(m, cx, 5, 3, 16, |n| Species::Bee.kind().food.contains(&n));
        self.at.is_some_and(|p| m.go_to(cx, [p[0] as f64 + 0.5, p[1] as f64 + 0.6, p[2] as f64 + 0.5], 1, 1.2))
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.time < 600 && !m.is(flag::NECTAR) && !cx.rain && m.foe.is_none() && !m.frightened()
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.time = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        self.wait = 200;
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(p) = self.at else { return };
        let to = [p[0] as f64 + 0.5, p[1] as f64 + 0.6, p[2] as f64 + 0.5];
        self.time += 1;
        if distance2(m.at, to) > 1.5 {
            if m.idle_nav() {
                m.go_to(cx, to, 0, 1.2);
            }
            return;
        }
        if self.time % 20 == 0 {
            let r = |m: &mut Mob| (m.random.float() * 2.0 - 1.0) as f64 * 0.33;
            m.moving = Move::To([to[0] + r(m), to[1], to[2] + r(m)]);
            m.speed = 0.35;
            m.say("entity.bee.pollinate", cx.events);
        }
        m.count[2] += 1;
        if m.count[2] > reduced(400) {
            m.count[2] = 0;
            m.set(flag::NECTAR, true);
        }
    }
}
/// `AllayAi`: brings the one it likes more of what they gave it.
#[derive(Clone, Debug)]
struct Fetch;
impl Goal for Fetch {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.held.is_some_and(|h| m.count[1] > 0 || cx.lying.iter().any(|l| l.item == h && distance2(l.at, m.at) < 1024.0 && distance2(l.at, cx.player.at) > 4.0))
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(h) = m.held else { return };
        if m.count[1] > 0 {
            // Back with it.
            if distance2(m.at, cx.player.at) < 9.0 {
                cx.events.push(Event::Drop { name: h.name(), count: m.count[1] as u8, at: [m.at[0], m.at[1] + 0.2, m.at[2]] });
                m.say("entity.allay.item_thrown", cx.events);
                m.count[1] = 0;
            } else {
                m.go_to(cx, cx.player.eye, 1, 2.25);
            }
            return;
        }
        let near = cx.lying.iter().filter(|l| l.item == h && distance2(l.at, cx.player.at) > 4.0).map(|l| (distance2(l.at, m.at), l.at)).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((d, at)) = near {
            if d < 2.0 {
                cx.events.push(Event::Take { by: m.id, at });
                m.count[1] = 1;
                m.say("entity.allay.item_taken", cx.events);
            } else {
                m.go_to(cx, [at[0], at[1] + 0.3, at[2]], 0, 1.75);
            }
        }
    }
}

// Villages.

fn bed_head(n: &str) -> bool {
    n.ends_with("_bed")
}
// `SleepInBed`: at night to the nearest bed that is free.
lasting!(Bed, MOVE | LOOK | JUMP);
impl Goal for Bed {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if cx.day() || m.frightened() {
            return false;
        }
        self.0 = (self.0 - 1).max(0);
        if m.home.is_none_or(|h| cx.w.block(h[0], h[1], h[2]).is_some() && !bed_head(cx.block(h))) {
            // Nobody else's.
            m.home = probe(m, cx, 20, 5, 48, bed_head).and_then(|p| {
                let id = cx.w.block(p[0], p[1], p[2])?;
                (cx.w.blocks().property(id, "part") == Some("head") && !cx.others.iter().any(|o| o.id != m.id && distance2(o.at, middle(p)) < 1.0)).then_some(p)
            });
        }
        self.0 == 0 && m.home.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        !cx.day() && !m.frightened() && m.home.is_some_and(|h| bed_head(cx.block(h))) && self.0 < 900
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.is(flag::SLEEP) {
            m.set(flag::SLEEP, false);
            m.at[1] += 0.3;
        }
        self.0 = if self.0 >= 900 { 300 } else { 0 };
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(h) = m.home else { return };
        if m.is(flag::SLEEP) {
            m.moving = Move::Wait;
            return;
        }
        self.0 += 1;
        if distance2(m.at, middle(h)) < 2.6 {
            m.set(flag::SLEEP, true);
            m.stop();
            m.at = [h[0] as f64 + 0.5, h[1] as f64 + 0.5625, h[2] as f64 + 0.5];
            m.velocity = [0.0; 3];
            let way = cx.w.block(h[0], h[1], h[2]).and_then(|id| cx.w.blocks().property(id, "facing"));
            m.yaw = match way {
                Some("south") => 0.0,
                Some("west") => 90.0,
                Some("east") => 270.0,
                _ => 180.0,
            };
            (m.body_yaw, m.head_yaw) = (m.yaw, m.yaw);
            self.0 = 0;
        } else if m.idle_nav() {
            m.go_to(cx, middle(h), 1, 0.6);
        }
    }
}
/// Under a roof when it is dark or rains, `InsideBrownianWalk`.
#[derive(Clone, Debug)]
struct Indoors;
impl Goal for Indoors {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let p = m.at.map(|v| v.floor() as i32);
        let covered = |p: [i32; 3]| cx.w.light(p[0], p[1] + 1, p[2]).0 < 15;
        if cx.day() && !cx.rain || covered(p) || m.random.int(10) != 0 {
            return false;
        }
        let to = (0..12).find_map(|_| {
            let q = [p[0] + m.random.int(33) - 16, p[1] + m.random.int(7) - 3, p[2] + m.random.int(33) - 16];
            (covered(q) && path::kind(cx.w, q[0], q[1], q[2]) == path::Kind::Walkable).then(|| middle(q))
        });
        to.is_some_and(|to| m.go_to(cx, to, 0, 0.6))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}
/// What each trade works at, and how that sounds.
fn workplace(trade: u8) -> (&'static str, &'static str) {
    match crate::looks::TRADES[trade as usize % 15] {
        "armorer" => ("blast_furnace", "entity.villager.work_armorer"),
        "butcher" => ("smoker", "entity.villager.work_butcher"),
        "cartographer" => ("cartography_table", "entity.villager.work_cartographer"),
        "cleric" => ("brewing_stand", "entity.villager.work_cleric"),
        "farmer" => ("composter", "entity.villager.work_farmer"),
        "fisherman" => ("barrel", "entity.villager.work_fisherman"),
        "fletcher" => ("fletching_table", "entity.villager.work_fletcher"),
        "leatherworker" => ("cauldron", "entity.villager.work_leatherworker"),
        "librarian" => ("lectern", "entity.villager.work_librarian"),
        "mason" => ("stonecutter", "entity.villager.work_mason"),
        "shepherd" => ("loom", "entity.villager.work_shepherd"),
        "toolsmith" => ("smithing_table", "entity.villager.work_toolsmith"),
        "weaponsmith" => ("grindstone", "entity.villager.work_weaponsmith"),
        _ => ("", ""),
    }
}
// `WorkAtPoi`. One without a trade takes that of a workplace it finds.
lasting!(Work, MOVE | LOOK);
impl Goal for Work {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 = (self.0 - 1).max(0);
        if self.0 > 0 || !cx.day() || m.baby() || m.species != Species::Villager || m.second == 11 {
            return false;
        }
        self.0 = 20;
        let own = workplace(m.second).0;
        let found = if own.is_empty() { probe(m, cx, 14, 3, 48, |n| (1..15).any(|t| t != 11 && workplace(t).0 == n)) } else { probe(m, cx, 14, 3, 48, |n| n == own) };
        let Some(p) = found else { return false };
        if own.is_empty() {
            let name = cx.block(p).to_string();
            m.second = (1..15).find(|&t| t != 11 && workplace(t).0 == name).unwrap_or(0);
        }
        m.aim = middle(p);
        m.go_to(cx, middle(p), 1, 0.5)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 < 300 && cx.day() && !m.frightened()
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = 200 + m.random.int(400);
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 += 1;
        if m.idle_nav() {
            m.look_at([m.aim[0], m.aim[1] + 0.8, m.aim[2]], 10.0, 40.0);
            if distance2(m.at, m.aim) < 5.0 && m.random.int(60) == 0 {
                m.say(workplace(m.second).1, cx.events);
            }
        }
    }
}
// `SocializeAtBell` and children at play.
lasting!(Meet, MOVE | LOOK);
impl Goal for Meet {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !cx.day() || m.random.int(if m.baby() { 20 } else { 200 }) != 0 {
            return false;
        }
        let baby = m.baby();
        let other = cx.nearest(m, 16.0, |o| o.species == Species::Villager && o.baby == baby && distance2(o.at, m.at) > 9.0).map(|o| o.at);
        other.is_some_and(|at| m.go_to(cx, at, 1, if baby { 1.0 } else { 0.5 }))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && !m.frightened()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(if m.baby() { 60 } else { 200 });
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        if let Some(o) = cx.nearest(m, 4.0, |o| o.species == Species::Villager).copied() {
            m.look_at([o.at[0], o.at[1] + o.eye as f64, o.at[2]], 10.0, 40.0);
        }
    }
}
/// `MoveBackToVillageGoal`: a golem stays with the people it guards.
#[derive(Clone, Debug)]
struct Homeward(f32);
impl Goal for Homeward {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(h) = m.home.filter(|h| distance2(m.at, middle(*h)) > 32.0 * 32.0) else { return false };
        let to = somewhere(m, cx, 15, 7, Some(std::array::from_fn(|i| 2.0 * m.at[i] - h[i] as f64)));
        to.is_some_and(|to| m.go_to(cx, to, 0, self.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}
// `OfferFlowerGoal`: a golem holds out a poppy to a child.
lasting!(Flower, MOVE | LOOK);
impl Goal for Flower {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        cx.day() && m.random.int(reduced(8000)) == 0 && cx.nearest(m, 6.0, |o| o.species == Species::Villager).is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && m.foe.is_none()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(400);
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.count[1] = 0;
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        m.count[1] = self.0 * 2;
        if let Some(o) = cx.nearest(m, 8.0, |o| o.species == Species::Villager).copied() {
            m.look_at([o.at[0], o.at[1] + o.eye as f64, o.at[2]], 30.0, 30.0);
        }
    }
}

// Endermen.

/// Whether the player looks one in the eyes: `isLookingAtMe`.
fn stared_at(m: &Mob, cx: &Cx, within: f64, close: f64) -> bool {
    let p = cx.player;
    if !p.alive || !p.hunted {
        return false;
    }
    let e = m.eye();
    let d: [f64; 3] = std::array::from_fn(|i| e[i] - p.eye[i]);
    let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
    let dot = (0..3).map(|i| d[i] / l * p.sight[i] as f64).sum::<f64>();
    l < within && dot > 1.0 - close / l && crate::blocks::clear(cx.w, p.eye, e)
}
/// `EnderMan.EndermanLookForPlayerGoal`.
#[derive(Clone, Debug)]
struct Stared(i32);
impl Goal for Stared {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if stared_at(m, cx, 64.0, 0.025) {
            self.0 = 5;
            m.foe = Some(Who::Player);
            m.set(flag::ANGRY, true);
            m.say("entity.enderman.stare", cx.events);
            return true;
        }
        false
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        cx.player.alive && cx.player.hunted && distance2(m.at, cx.player.at) < 80.0 * 80.0
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
        m.set(flag::ANGRY, false);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        // It is behind one when one looks at it from close by, and comes nearer when one is far.
        let d = distance2(m.at, cx.player.at);
        self.0 += 1;
        if stared_at(m, cx, 64.0, 0.025) {
            if d < 16.0 {
                super::ways::teleport(m, cx, None);
            }
            self.0 = 0;
        } else if d > 256.0 && self.0 >= 15 && super::ways::teleport(m, cx, Some(cx.player.at)) {
            self.0 = 0;
        }
    }
}
/// `EnderMan.EndermanFreezeWhenLookedAt`.
#[derive(Clone, Debug)]
struct Freeze;
impl Goal for Freeze {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.foe == Some(Who::Player) && distance2(m.at, cx.player.at) < 256.0 && stared_at(m, cx, 64.0, 0.025)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.look_at(cx.player.eye, 10.0, 40.0);
    }
}
fn portable(n: &str) -> bool {
    matches!(n, "grass_block" | "dirt" | "coarse_dirt" | "podzol" | "mycelium" | "sand" | "red_sand" | "gravel" | "clay" | "cactus" | "tnt" | "melon" | "pumpkin" | "carved_pumpkin" | "brown_mushroom" | "red_mushroom" | "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "oxeye_daisy" | "cornflower" | "moss_block" | "mud")
}
#[derive(Clone, Debug)]
struct TakeBlock;
impl Goal for TakeBlock {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.carries == 0 && m.random.int(reduced(20)) == 0
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let e = m.eye();
        let p = [m.at[0] - 2.0 + m.random.double() * 4.0, m.at[1] + m.random.double() * 3.0, m.at[2] - 2.0 + m.random.double() * 4.0].map(|v| v.floor() as i32);
        let Some(id) = cx.w.block(p[0], p[1], p[2]) else { return };
        if portable(cx.block(p)) && crate::blocks::clear(cx.w, [e[0], p[1] as f64 + 1.1, e[2]], [p[0] as f64 + 0.5, p[1] as f64 + 1.1, p[2] as f64 + 0.5]) {
            m.carries = id;
            m.set(flag::KEEP, true);
            cx.events.push(Event::Put { at: p, name: "air".into(), loud: true });
        }
    }
}
#[derive(Clone, Debug)]
struct LeaveBlock;
impl Goal for LeaveBlock {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.carries != 0 && m.random.int(reduced(2000)) == 0
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let p = [m.at[0] - 1.0 + m.random.double() * 2.0, m.at[1] + m.random.double() * 2.0, m.at[2] - 1.0 + m.random.double() * 2.0].map(|v| v.floor() as i32);
        if cx.w.block(p[0], p[1], p[2]) == Some(0) && cx.w.info(p[0], p[1] - 1, p[2]).is_some_and(|i| i.solid()) {
            let name = cx.w.blocks().names[m.carries as usize].clone();
            m.carries = 0;
            m.set(flag::KEEP, false);
            cx.events.push(Event::Put { at: p, name, loud: true });
        }
    }
}
/// `Silverfish.SilverfishMergeWithStoneGoal`.
#[derive(Clone, Debug)]
struct Burrow;
impl Goal for Burrow {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_none() && m.idle_nav() && m.random.int(reduced(10)) == 0
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let d = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]][m.random.int(6) as usize];
        let p: [i32; 3] = std::array::from_fn(|i| (m.at[i] + if i == 1 { 0.5 } else { 0.0 }).floor() as i32 + d[i]);
        let n = cx.block(p);
        if matches!(n, "stone" | "cobblestone" | "stone_bricks" | "mossy_stone_bricks" | "cracked_stone_bricks" | "chiseled_stone_bricks" | "deepslate") {
            cx.events.push(Event::Put { at: p, name: format!("infested_{n}"), loud: false });
            (m.health, m.dying) = (0.0, 100);
        }
    }
}

// Slimes.

#[derive(Clone, Debug)]
struct CubeFloat;
impl Goal for CubeFloat {
    copy!();
    fn flags(&self) -> u8 {
        JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.wet
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.random.float() < 0.8 {
            m.jump = true;
        }
        (m.moving, m.speed) = (Move::To(m.at), 1.2);
    }
}
#[derive(Clone, Debug)]
struct CubeAttack(i32);
impl Goal for CubeAttack {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 -= 1;
        m.foe.is_some() && self.0 > 0
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = reduced(300);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(f) = m.foe.and_then(|w| cx.foe(w)) {
            m.v[2] = facing(m.at, f.at).0;
        }
    }
}
#[derive(Clone, Debug)]
struct CubeTurn(i32);
impl Goal for CubeTurn {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_none() && (m.on_ground || m.wet)
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 -= 1;
        if self.0 <= 0 {
            self.0 = reduced(40 + m.random.int(60));
            m.v[2] = m.random.int(360) as f32;
        }
    }
}
/// A sulfur cube comes for a block it could swallow.
#[derive(Clone, Debug)]
struct CubeTempt;
impl Goal for CubeTempt {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.carries == 0 && cx.player.alive && cx.player.holds.is_some_and(|t| t.name() == "slime_ball") && distance2(m.at, cx.player.at) < 100.0
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.v[2] = facing(m.at, cx.player.at).0;
    }
}
#[derive(Clone, Debug)]
struct CubeHop;
impl Goal for CubeHop {
    copy!();
    fn flags(&self) -> u8 {
        JUMP | MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.carries == 0
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        (m.moving, m.speed) = (Move::To(m.at), 1.0);
    }
}

// Phantoms.

/// `Phantom.PhantomAttackStrategyGoal`: from time to time it comes down. `home` is what it circles.
#[derive(Clone, Debug)]
struct Strategy(i32);
impl Strategy {
    fn above(m: &mut Mob, cx: &Cx) {
        if let Some(f) = m.foe.and_then(|w| cx.foe(w)) {
            m.home = Some([f.at[0].floor() as i32, (f.at[1].floor() as i32 + 20 + m.random.int(20)).max(64), f.at[2].floor() as i32]);
        }
    }
}
impl Goal for Strategy {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some()
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 = reduced(10);
        m.set(flag::CHARGE, false);
        Self::above(m, cx);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if let Some(h) = &mut m.home {
            h[1] = h[1].max(70) + m.random.int(10);
        }
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if !m.is(flag::CHARGE) {
            self.0 -= 1;
            if self.0 <= 0 {
                m.set(flag::CHARGE, true);
                Self::above(m, cx);
                self.0 = reduced((8 + m.random.int(4)) * 20);
                m.say("entity.phantom.swoop", cx.events);
            }
        }
    }
}
#[derive(Clone, Debug)]
struct Sweep;
impl Goal for Sweep {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some() && m.is(flag::CHARGE)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // Cats keep them off.
        m.foe.is_some() && m.is(flag::CHARGE) && (m.age % 20 != 0 || cx.nearest(m, 16.0, |o| o.species == Species::Cat).is_none())
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::CHARGE, false);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.aim = [f.at[0], f.at[1] + f.height as f64 * 0.5, f.at[2]];
        if touches(m, &f, 0.2) {
            strike(m, &f, cx);
            m.set(flag::CHARGE, false);
        } else if m.bumped || m.hurt > 0 {
            m.set(flag::CHARGE, false);
        }
    }
}
#[derive(Clone, Debug, Default)]
struct Circle {
    angle: f32,
    far: f32,
    high: f32,
    way: f32,
}
impl Circle {
    fn next(&mut self, m: &mut Mob) {
        let h = *m.home.get_or_insert(m.at.map(|v| v.floor() as i32));
        self.angle += self.way * PI / 12.0;
        m.aim = [h[0] as f64 + (self.far * self.angle.cos()) as f64, h[1] as f64 + (self.high - 4.0) as f64, h[2] as f64 + (self.far * self.angle.sin()) as f64];
    }
}
impl Goal for Circle {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_none() || !m.is(flag::CHARGE)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.far = 5.0 + m.random.float() * 10.0;
        self.high = -4.0 + m.random.float() * 9.0;
        self.way = if m.random.int(2) == 0 { 1.0 } else { -1.0 };
        self.next(m);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if m.random.int(reduced(350)) == 0 {
            self.high = -4.0 + m.random.float() * 9.0;
        }
        if m.random.int(reduced(250)) == 0 {
            self.far += 1.0;
            if self.far > 15.0 {
                (self.far, self.way) = (5.0, -self.way);
            }
        }
        if distance2(m.at, m.aim) < 4.0 {
            self.next(m);
        }
        let p = m.at.map(|v| v.floor() as i32);
        let empty = |y: i32| cx.w.block(p[0], y, p[2]).is_none_or(|b| b == 0);
        if m.aim[1] < m.at[1] && !empty(p[1] - 1) {
            self.high = self.high.max(1.0);
            self.next(m);
        }
        if m.aim[1] > m.at[1] && !empty(p[1] + 1) {
            self.high = self.high.min(-1.0);
            self.next(m);
        }
    }
}

/// `Guardian.GuardianAttackGoal`: `count[0]` is how long its beam has been on, for the drawing of it.
#[derive(Clone, Debug)]
struct Beam(i32);
impl Goal for Beam {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| m.species == Species::ElderGuardian || distance2(m.at, f.at) > 9.0)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = -10;
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.count[0] = 0;
        m.foe = None;
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.stop();
        m.look_at(f.eye, 90.0, 90.0);
        if !m.sees(cx.w, &f) {
            m.foe = None;
            return;
        }
        self.0 += 1;
        let whole = if m.species == Species::ElderGuardian { 60 } else { 80 };
        if self.0 == 0 {
            m.say("entity.guardian.attack", cx.events);
        } else if self.0 >= whole {
            // Magic, and a blow besides.
            cx.events.push(Event::Hurt { who: f.who, damage: m.might + 1.0, from: m.at, by: m.id, ill: None, push: 0.0 });
            m.foe = None;
        }
        m.count[0] = self.0.max(0);
        m.aim = f.eye;
    }
}

// Illagers.

#[derive(Clone, Debug)]
struct Casting;
impl Goal for Casting {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.count[0] > 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(f) = m.foe.and_then(|w| cx.foe(w)) {
            m.look_at(f.eye, 75.0, 40.0);
        }
    }
}
/// `EvokerAttackSpellGoal` and `EvokerSummonSpellGoal`.
#[derive(Clone, Debug)]
struct Spell {
    fangs: bool,
    next: i32,
}
impl Goal for Spell {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.foe.is_none() || m.count[0] > 0 || m.age < self.next {
            return false;
        }
        self.fangs || cx.others.iter().filter(|o| o.species == Species::Vex && distance2(o.at, m.at) < 256.0).count() < m.random.int(8) as usize + 1
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some() && m.count[1] > 0
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let (warm, cast, every, name) = if self.fangs { (20, 40, 100, "entity.evoker.prepare_attack") } else { (20, 100, 340, "entity.evoker.prepare_summon") };
        (m.count[0], m.count[1], self.next) = (cast, warm, m.age + every);
        m.say(name, cx.events);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.count[1] -= 1;
        if m.count[1] != 0 {
            return;
        }
        m.say("entity.evoker.cast_spell", cx.events);
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        if !self.fangs {
            for _ in 0..3 {
                let at = [m.at[0] + (m.random.int(5) - 2) as f64, m.at[1] + 1.0, m.at[2] + (m.random.int(5) - 2) as f64];
                cx.events.push(Event::Birth { species: Species::Vex, at, size: 1, look: 0, baby: false, by: m.id });
            }
            return;
        }
        let a = (f.at[2] - m.at[2]).atan2(f.at[0] - m.at[0]);
        let mut fang = |far: f64, a: f64, wait: i32| cx.events.push(Event::Fangs { at: [m.at[0] + a.cos() * far, m.at[1].max(f.at[1]), m.at[2] + a.sin() * far], wait, by: m.id });
        if distance2(m.at, f.at) < 9.0 {
            (0..5).for_each(|i| fang(1.5, a + i as f64 * 0.4 * std::f64::consts::PI, 0));
            (0..8).for_each(|i| fang(2.5, a + i as f64 * 0.25 * std::f64::consts::PI + 1.2566, 3));
        } else {
            (0..16).for_each(|i| fang(1.25 * (i + 1) as f64, a, i));
        }
    }
}
/// `Vex.VexChargeAttackGoal`.
#[derive(Clone, Debug)]
struct VexCharge;
impl Goal for VexCharge {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.moving == Move::Wait && m.random.int(reduced(7)) == 0 && m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(m.at, f.at) > 4.0)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.moving != Move::Wait && m.is(flag::CHARGE) && m.foe.is_some()
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(f) = m.foe.and_then(|w| cx.foe(w)) {
            (m.moving, m.speed) = (Move::To(f.eye), 1.0);
        }
        m.set(flag::CHARGE, true);
        m.say("entity.vex.charge", cx.events);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::CHARGE, false);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        if touches(m, &f, 0.0) {
            strike(m, &f, cx);
            m.set(flag::CHARGE, false);
        } else if distance2(m.at, f.at) < 9.0 {
            (m.moving, m.speed) = (Move::To(f.eye), 1.0);
        }
    }
}
/// `Vex.VexRandomMoveGoal`.
#[derive(Clone, Debug)]
struct VexDrift;
impl Goal for VexDrift {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.moving == Move::Wait && m.random.int(reduced(7)) == 0
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let h = m.home.unwrap_or(m.at.map(|v| v.floor() as i32));
        for _ in 0..3 {
            let p = [h[0] + m.random.int(15) - 7, h[1] + m.random.int(11) - 5, h[2] + m.random.int(15) - 7];
            if cx.w.block(p[0], p[1], p[2]) == Some(0) {
                (m.moving, m.speed) = (Move::To(p.map(|v| v as f64 + 0.5)), 0.25);
                break;
            }
        }
    }
}

// The warden, the breeze.

// `SonicBoom`: what it cannot reach it shouts at. `count[1]` is its anger.
lasting!(SonicBoom, MOVE | LOOK);
impl Goal for SonicBoom {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 -= 1;
        self.0 <= 0 && m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| (m.at[0] - f.at[0]).hypot(m.at[2] - f.at[2]) < 15.0 && (m.at[1] - f.at[1]).abs() < 20.0 && !touches(m, &f, 1.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && m.foe.is_some()
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 = 60;
        m.stop();
        m.clock[1] = m.age;
        m.say("entity.warden.sonic_charge", cx.events);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(40);
        m.play(1, false);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.look_at(f.eye, 30.0, 30.0);
        if self.0 == 26 {
            m.say("entity.warden.sonic_boom", cx.events);
            let from = [m.at[0], m.at[1] + 1.6, m.at[2]];
            let l = distance2(from, f.eye).sqrt();
            for i in 1..(l as i32 + 7) {
                let t = i as f64 / l;
                cx.events.push(Event::Dust { dust: Dust::Boom, at: std::array::from_fn(|k| from[k] + (f.eye[k] - from[k]) * t), spread: 0.0, count: 1 });
            }
            cx.events.push(Event::Hurt { who: f.who, damage: 10.0, from: m.at, by: m.id, ill: None, push: 1.2 });
        }
    }
}
// It is blind: it goes where it last heard something, `home`.
lasting!(Listen, MOVE);
impl Goal for Listen {
    copy!();
    fn flags(&self) -> u8 {
        Self::FLAGS
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_none() && m.home.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0 && m.foe.is_none() && m.home.is_some()
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 = 100;
        m.clock[5] = m.age;
        m.say("entity.warden.sniff", cx.events);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.home = None;
        m.play(5, false);
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        let Some(h) = m.home else { return };
        if distance2(m.at, middle(h)) < 6.0 {
            self.0 = 0;
        } else if m.idle_nav() {
            m.go_to(cx, middle(h), 2, 0.7);
        }
    }
}
/// `BreezeAi`: it jumps about its foe and shoots wind at it. `act` is 1 while it shoots, 2 while it gathers for a jump
/// and 3 in the air.
#[derive(Clone, Debug)]
struct BreezeFight {
    wait: i32,
    act: u8,
    land: i32,
}
impl Goal for BreezeFight {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some()
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.clock[1..].fill(i32::MIN);
        self.act = 0;
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.look_at(f.eye, 25.0, 40.0);
        m.yaw = super::toward(m.yaw, facing(m.at, f.at).0, 25.0);
        self.wait -= 1;
        match self.act {
            1 => {
                if self.wait == 4 {
                    throw(m, &f, 0.3, 0.0, 0.7, 5.0, Shot::Wind, 1.0, cx);
                    m.say("entity.breeze.shoot", cx.events);
                }
                if self.wait <= 0 {
                    (self.act, self.wait) = (0, 10);
                    m.play(1, false);
                }
            }
            2 => {
                if self.wait <= 0 {
                    // Around its foe, a good way off.
                    let a = m.random.float() * TAU;
                    let far = 4.0 + m.random.float() * 6.0;
                    let to = [f.at[0] + (a.cos() * far) as f64, f.at[1], f.at[2] + (a.sin() * far) as f64];
                    let d = [(to[0] - m.at[0]) as f32, (to[2] - m.at[2]) as f32];
                    let l = d[0].hypot(d[1]).clamp(1.0, 14.0);
                    let along = (l * 0.09).min(1.2);
                    m.velocity = [d[0] / l * along, 0.75 + m.random.float() * 0.25, d[1] / l * along];
                    m.on_ground = false;
                    (self.act, self.land) = (3, 0);
                    m.play(4, false);
                    m.play(5, true);
                    m.say("entity.breeze.jump", cx.events);
                }
            }
            3 => {
                self.land += 1;
                if m.on_ground && self.land > 4 || self.land > 60 {
                    m.play(5, false);
                    m.say("entity.breeze.land", cx.events);
                    (self.act, self.wait) = (0, 5);
                }
            }
            _ if self.wait <= 0 && m.on_ground => {
                let near = distance2(m.at, f.at) < 256.0 && m.sees(cx.w, &f);
                if near && m.random.int(3) != 0 {
                    (self.act, self.wait) = (1, 22);
                    m.play(1, true);
                    m.say("entity.breeze.inhale", cx.events);
                } else {
                    (self.act, self.wait) = (2, 24);
                    m.play(4, true);
                    m.say("entity.breeze.charge", cx.events);
                }
            }
            _ => {}
        }
    }
}
