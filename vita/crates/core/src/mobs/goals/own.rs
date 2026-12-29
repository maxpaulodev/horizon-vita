//! What each kind of mob wants, and the goals that are only for some.
use super::*;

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
        // Cattle: `panic`, `tempt` and `parent` are how fast they run, come and follow.
        let farm = |g: &mut Goals, panic: f32, tempt: f32, parent: f32| {
            g.add(0, Float);
            g.add(1, Panic::new(panic));
            g.add(2, Breed::new(1.0));
            g.add(3, Tempt::new(tempt));
            g.add(4, FollowParent::new(parent));
            g.add(6, Stroll::new(1.0, 120));
            g.add(7, LookAt::player(6.0));
            g.add(8, LookAround::default());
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
                g.add(0, Float);
                g.add(1, Panic::lasting(2.0));
                g.add(2, minds::Ram::new());
                g.add(3, minds::Spring::new());
                g.add(4, Breed::new(1.0));
                g.add(5, Tempt::new(1.25));
                g.add(6, minds::FollowAdult(1.25));
                g.add(7, minds::Roam::new(1.0, 2, 2, 1));
                g.add(8, minds::Glance::default());
            }
            S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse => {
                g.add(2, Breed::new(1.0));
                g.add(4, FollowParent::new(1.0));
                g.add(6, Stroll::new(0.7, 120));
                g.add(7, LookAt::player(6.0));
                g.add(8, LookAround::default());
                g.add(9, Rear::default());
                // `addBehaviourGoals`: the dead ones have fewer.
                match s {
                    S::SkeletonHorse => {}
                    S::ZombieHorse => {
                        g.add(0, Float);
                        g.add(3, Tempt::new(1.25));
                    }
                    _ => {
                        g.add(0, Float);
                        g.add(1, Panic::new(1.2));
                        g.add(3, Tempt::new(1.25));
                    }
                }
            }
            S::Llama | S::TraderLlama => {
                g.add(0, Float);
                g.add(2, Caravan::default());
                g.add(3, Ranged::new(1.25, 40, 40, 20.0, spit));
                g.add(3, Panic::new(1.2));
                g.add(4, Breed::new(1.0));
                g.add(5, Tempt::new(1.25));
                g.add(6, FollowParent::new(1.0));
                g.add(7, Stroll::new(0.7, 120));
                g.add(8, LookAt::player(6.0));
                g.add(9, LookAround::default());
                g.add(1, Revenge::new());
                g.add(2, Hunt { reach: true, part: 0.25, ..Hunt::of(|_, s| s.species == S::Wolf && !s.tame, 16).blind() });
                if s == S::TraderLlama {
                    g.add(1, Panic::new(2.0));
                    g.add(1, DefendTrader(-1000));
                    g.add(2, Hunt::of(|_, s| s.species.zombie(), 10));
                    g.add(2, Hunt::of(|_, s| s.species.illager(), 10));
                }
            }
            S::Rabbit => {
                g.add(1, Float);
                g.add(1, Panic::new(2.2));
                g.add(2, Breed::new(0.8));
                g.add(3, Tempt::new(1.0));
                g.add(4, Avoid::new(|m, cx| by_player(m, cx, 8.0), 2.2, 2.2));
                g.add(4, Avoid::new(|m, cx| danger(m, cx, 10.0, false, |s| s.species == S::Wolf), 2.2, 2.2));
                g.add(4, Avoid::new(|m, cx| danger(m, cx, 4.0, false, |s| s.species.monster()), 2.2, 2.2));
                g.add(5, Errand::new(Task::Garden, 0.7, 16, 1));
                g.add(6, Stroll::new(0.6, 120));
                g.add(11, LookAt::player(10.0));
            }
            S::Fox => {
                g.add(0, Float);
                g.add(1, Planted(0));
                g.add(2, Panic::new(2.2));
                g.add(3, Breed::new(1.0));
                // A fox that has been brought up by the player, or defends them, does not run.
                g.add(4, Avoid::new(|m, cx| if m.is(flag::TAME | flag::DEFENDS) || cx.player.sneaks { None } else { danger(m, cx, 16.0, true, |_| false) }, 1.6, 1.4));
                g.add(4, Avoid::new(|m, cx| if m.is(flag::DEFENDS) { None } else { danger(m, cx, 8.0, false, |s| s.species == S::PolarBear || s.species == S::Wolf && !s.tame) }, 1.6, 1.4));
                g.add(5, Stalk);
                g.add(6, Pounce);
                g.add(6, Shelter(100));
                g.add(7, Melee::after(1.2));
                g.add(7, FoxSleep(0));
                g.add(8, FollowParent::new(1.25));
                g.add(9, ThroughVillage(200));
                g.add(10, Errand::new(Task::Berries, 1.2, 12, 1));
                g.add(10, Leap(0.4));
                g.add(11, Stroll::new(1.0, 120));
                g.add(11, SeekFood);
                g.add(12, LookAt::player(24.0));
                g.add(13, FoxSit(0, 0, [0.0; 2]));
                g.add(3, Guard::for_player());
                // The red ones like chickens better, the white ones fish.
                g.add(4, Hunt::of(|m, s| if m.look == 0 { matches!(s.species, S::Chicken | S::Rabbit) } else { schooling(s.species) }, 10).blind());
                g.add(4, Hunt::of(|m, s| m.look == 0 && small_turtle(s), 10).blind());
                g.add(6, Hunt::of(|m, s| if m.look != 0 { matches!(s.species, S::Chicken | S::Rabbit) } else { schooling(s.species) }, 20).blind());
                g.add(6, Hunt::of(|m, s| m.look != 0 && small_turtle(s), 10).blind());
            }
            S::Wolf => {
                g.add(1, Float);
                g.add(1, Panic::of_place(1.5));
                g.add(2, Sit);
                // `avoidLlama`: the stronger the llama, the likelier.
                g.add(3, Avoid::new(|m, cx| if m.is(flag::TAME) { None } else { danger(m, cx, 24.0, false, |s| matches!(s.species, S::Llama | S::TraderLlama) && s.size >= m.random.clone().int(5)) }, 1.5, 1.5));
                g.add(4, Leap(0.4));
                g.add(5, Melee::after(1.0));
                g.add(6, FollowOwner { near: 2.0, far: 10.0, wait: 0 });
                g.add(7, Breed::new(1.0));
                g.add(8, Stroll::new(1.0, 120));
                g.add(9, Beg(0));
                g.add(10, LookAt::player(8.0));
                g.add(10, LookAround::default());
                g.add(1, Guard { quarry: false, done: 0 });
                g.add(2, Guard { quarry: true, done: 0 });
                g.add(3, Revenge::calling());
                g.add(4, Hunt::grudge());
                g.add(5, Hunt { wild: true, ..Hunt::of(|_, s| matches!(s.species, S::Sheep | S::Rabbit | S::Fox), 10).blind() });
                g.add(6, Hunt { wild: true, ..Hunt::of(|_, s| small_turtle(s), 10).blind() });
                g.add(7, Hunt::of(|_, s| bony(s.species), 10).blind());
            }
            S::Cat => {
                g.add(1, Float);
                g.add(1, Panic::new(1.5));
                g.add(2, Sit);
                g.add(4, Tempt::shy(0.6));
                g.add(4, Avoid::new(|m, cx| if m.is(flag::TAME) { None } else { danger(m, cx, 16.0, true, |_| false) }, 0.8, 1.33));
                g.add(5, Errand { from: -2, ..Errand::new(Task::Bed, 1.1, 8, 6) });
                g.add(6, FollowOwner { near: 5.0, far: 10.0, wait: 0 });
                g.add(7, Errand::new(Task::Seat, 0.8, 8, 1));
                g.add(8, Leap(0.3));
                g.add(9, Pet::default());
                g.add(10, Breed::new(0.8));
                g.add(11, Stroll::new(0.8, 120));
                g.add(12, LookAt::player(10.0));
                g.add(1, Hunt { wild: true, ..Hunt::of(|_, s| s.species == S::Rabbit, 10).blind() });
                g.add(1, Hunt { wild: true, ..Hunt::of(|_, s| small_turtle(s), 10).blind() });
            }
            S::Ocelot => {
                g.add(1, Float);
                g.add(3, Tempt::shy(0.6));
                // `TAME` is its trust.
                g.add(4, Avoid::new(|m, cx| if m.is(flag::TAME) { None } else { danger(m, cx, 16.0, true, |_| false) }, 0.8, 1.33));
                g.add(7, Leap(0.3));
                g.add(8, Pet::default());
                g.add(9, Breed::new(0.8));
                g.add(10, Stroll::new(0.8, 120));
                g.add(11, LookAt::player(10.0));
                g.add(1, Hunt::of(|_, s| s.species == S::Chicken, 10).blind());
                g.add(1, Hunt::of(|_, s| small_turtle(s), 10).blind());
            }
            S::Parrot => {
                g.add(0, Panic::new(1.25));
                g.add(0, Float);
                g.add(1, LookAt::player(8.0));
                g.add(2, Sit);
                g.add(2, FollowOwner { near: 1.0, far: 5.0, wait: 0 });
                g.add(2, FlyAbout { speed: 1.0, every: 120 });
                g.add(3, Tag { who: None, wait: 0 });
            }
            S::Panda => {
                g.add(0, Float);
                g.add(2, Panic::of_place(2.0));
                g.add(2, Breed::new(1.0));
                g.add(3, Melee::after(1.2));
                g.add(4, Tempt::new(1.0));
                g.add(6, Avoid::new(|m, cx| if m.look == 2 && at_ease(m, cx) { by_player(m, cx, 8.0) } else { None }, 2.0, 2.0));
                g.add(6, Avoid::new(|m, cx| if m.look == 2 && at_ease(m, cx) { danger(m, cx, 4.0, false, |s| s.species.monster()) } else { None }, 2.0, 2.0));
                g.add(7, PandaSit(0));
                g.add(8, PandaBack(0));
                g.add(8, PandaSneeze);
                g.add(9, LookAt::player(6.0));
                g.add(10, LookAround::default());
                g.add(12, PandaRoll);
                g.add(13, FollowParent::new(1.25));
                g.add(14, Stroll::new(1.0, 120));
                g.add(1, Revenge::calling());
            }
            S::PolarBear => {
                g.add(0, Float);
                g.add(1, Melee { bear: true, ..Melee::after(1.25) });
                g.add(1, Panic::of_place(2.0));
                g.add(4, FollowParent::new(1.25));
                g.add(5, Stroll::new(1.0, 120));
                g.add(6, LookAt::player(6.0));
                g.add(7, LookAround::default());
                g.add(1, Revenge::calling());
                g.add(2, Hunt { every: 20, reach: true, part: 0.5, ..Hunt::when(|m, cx| !m.baby() && cx.others.iter().any(|o| o.species == S::PolarBear && o.baby && distance2(o.at, m.at) < 90.0 && (o.at[1] - m.at[1]).abs() < 5.4)) });
                g.add(3, Hunt::grudge());
                g.add(4, Hunt { reach: true, ..Hunt::of(|m, s| !m.baby() && s.species == S::Fox, 10) });
            }
            S::Turtle => {
                g.add(0, Panic { water: 7, ..Panic::new(1.2) });
                g.add(1, Breed::new(1.0));
                g.add(1, Errand::new(Task::Nest, 1.0, 16, 1));
                g.add(2, Tempt::new(1.1));
                g.add(3, Errand { from: -1, ..Errand::new(Task::Water, 1.0, 24, 1) });
                g.add(4, ToHome::default());
                g.add(7, Travel(false));
                g.add(8, LookAt::player(8.0));
                g.add(9, Stroll::new(1.0, 100));
            }
            S::Armadillo => {
                g.add(0, Float);
                // Only fire and the like make it run; from others it rolls up.
                g.add(1, Panic { lasts: true, ..Panic::of_place(2.0) });
                g.add(2, minds::BallUp::default());
                g.add(3, Breed::new(1.0));
                g.add(4, Tempt::new(1.25));
                g.add(5, minds::FollowAdult(1.25));
                g.add(6, minds::Roam::new(1.0, 1, 1, 1));
                g.add(7, minds::Glance::default());
                g.add(8, minds::Peer::new());
            }
            S::Camel => {
                g.add(0, Float);
                g.add(1, Panic::lasting(4.0));
                g.add(3, Breed::new(1.0));
                g.add(4, Tempt::new(2.5));
                g.add(5, minds::FollowAdult(2.5));
                g.add(6, minds::Roam::new(2.0, 1, 1, 1).with(minds::Extra::Sit, 1, 0));
                g.add(7, minds::Glance::default());
                g.add(8, minds::Peer::new());
            }
            S::Bee => {
                g.add(0, Melee::after(1.4));
                g.add(1, IntoHive);
                g.add(2, Breed::new(1.0));
                g.add(3, Tempt::new(1.25));
                g.add(4, Pollinate::default());
                g.add(5, FollowParent::new(1.25));
                g.add(5, FindHive);
                g.add(5, ToHive::default());
                g.add(6, ToFlower(0));
                g.add(7, HelpCrops);
                g.add(8, FlyAbout { speed: 1.0, every: 20 });
                g.add(9, Float);
                g.add(1, Revenge::calling());
                g.add(2, Hunt::grudge());
            }
            S::Allay => {
                g.add(0, Float);
                g.add(1, Panic::lasting(2.5));
                g.add(2, deep::Fetch::default());
                g.add(7, minds::Roam::new(1.0, 2, 2, 1));
                g.add(8, minds::Glance::default());
            }
            S::Frog => {
                g.add(1, Panic::lasting(2.0));
                g.add(2, minds::Lick::default());
                g.add(3, minds::LaySpawn(0));
                g.add(4, minds::Spring::new());
                g.add(5, Breed::new(1.0));
                g.add(6, Tempt::new(1.25));
                g.add(7, minds::Find { land: true, range: 8, speed: 1.5, next: 0 });
                g.add(8, minds::SwimOn { swim: 0.75, walk: 0.0 });
                g.add(9, minds::Roam::new(1.0, 1, 1, 0).with(minds::Extra::Croak, 3, 2));
                g.add(10, minds::Glance::default());
            }
            S::Tadpole => {
                g.add(1, Panic::lasting(2.0));
                g.add(2, Tempt::new(1.25));
                g.add(3, minds::SwimOn { swim: 0.5, walk: 0.0 });
                g.add(4, minds::Glance::default());
            }
            S::Axolotl => {
                g.add(0, minds::PlayDead);
                g.add(1, minds::AxolotlFight::default());
                g.add(2, Breed::new(0.2));
                g.add(3, Tempt::new(0.5));
                g.add(4, minds::FollowAdult(0.6));
                g.add(5, minds::Find { land: false, range: 6, speed: 0.15, next: 0 });
                g.add(6, minds::SwimOn { swim: 0.5, walk: 0.15 });
                g.add(7, minds::Glance::default());
            }
            S::Squid | S::GlowSquid => {
                g.add(0, Drift);
                g.add(1, Jet);
            }
            S::Cod | S::Salmon | S::TropicalFish | S::Pufferfish => {
                g.add(0, Panic::new(1.25));
                // Of players of every kind.
                g.add(2, Avoid::new(|m, cx| by_player(m, cx, 8.0), 1.6, 1.4));
                g.add(4, Paddle { speed: 1.0, every: 40 });
                if s == S::Pufferfish {
                    g.add(1, Puff);
                } else {
                    g.add(5, Flock { wait: 200 });
                }
            }
            S::Dolphin => {
                g.add(0, Breathe);
                g.add(0, BackToWater);
                g.add(1, Treasure(false));
                g.add(2, SwimAlong);
                g.add(4, Paddle { speed: 1.0, every: 10 });
                g.add(4, LookAround::default());
                g.add(5, LookAt::player(6.0));
                g.add(5, DolphinJump(false));
                g.add(6, Melee::after(1.2));
                g.add(7, Toys(0));
                g.add(8, Toss);
                g.add(8, Escort::default());
                g.add(9, Avoid::new(|m, cx| danger(m, cx, 8.0, false, |s| matches!(s.species, S::Guardian | S::ElderGuardian)), 1.0, 1.0));
                g.add(1, Revenge::calling().sparing(|s| matches!(s, S::Guardian | S::ElderGuardian)));
            }
            S::Nautilus | S::ZombieNautilus => {
                // It strikes back even while it runs.
                g.add(0, deep::Dash::default());
                if s == S::Nautilus {
                    g.add(1, Panic::lasting(1.6));
                    g.add(2, Breed::new(0.4));
                    g.add(3, Tempt::new(1.3));
                } else {
                    g.add(3, Tempt::new(0.9));
                }
                g.add(4, minds::SwimOn { swim: 1.0, walk: 0.0 });
            }
            // `ways::bat`.
            S::Bat => {}
            S::Villager => {
                g.add(0, Float);
                g.add(1, villager::Brain::new());
            }
            S::WanderingTrader => {
                g.add(0, Float);
                g.add(0, DrinkUp);
                g.add(1, Avoid::new(|m, cx| danger(m, cx, 8.0, false, |s| s.species.zombie()), 0.5, 0.5));
                g.add(1, Avoid::new(|m, cx| danger(m, cx, 12.0, false, |s| s.species == S::Evoker), 0.5, 0.5));
                g.add(1, Avoid::new(|m, cx| danger(m, cx, 8.0, false, |s| matches!(s.species, S::Vindicator | S::Vex)), 0.5, 0.5));
                g.add(1, Avoid::new(|m, cx| danger(m, cx, 15.0, false, |s| s.species == S::Pillager), 0.5, 0.5));
                g.add(1, Panic::new(0.5));
                g.add(2, WanderTo);
                g.add(4, Homeward { speed: 0.35, within: 16.0 });
                g.add(8, Stroll::new(0.35, 120));
                g.add(9, LookAt { stands: true, chance: 1.0, ..LookAt::player(3.0) });
                g.add(10, LookAt::others(8.0, |_, _| true));
            }
            S::IronGolem => {
                g.add(1, Melee::after(1.0));
                g.add(2, Towards);
                g.add(2, BackToVillage);
                g.add(4, Patrol);
                g.add(5, Flower(0));
                g.add(7, LookAt::player(6.0));
                g.add(8, LookAround::default());
                // `DefendVillageTargetGoal`, `isPlayerCreated`.
                g.add(1, Hunt { every: 1, part: 12.0 / 16.0, ..Hunt::when(|m, cx| m.color == 0 && cx.others.iter().any(|o| o.species == S::Villager && o.wronged && (o.at[0] - m.at[0]).abs() < 11.0 && (o.at[2] - m.at[2]).abs() < 11.0 && (o.at[1] - m.at[1]).abs() < 10.7)) }.blind());
                g.add(2, Revenge::new());
                g.add(3, Hunt::grudge());
                g.add(3, Hunt::of(|_, s| (s.species.monster() || matches!(s.species, S::Slime | S::Phantom)) && s.species != S::Creeper, 5).blind());
            }
            S::Zombie | S::Husk | S::ZombieVillager | S::Frostbite | S::Drowned => {
                g.add(4, Errand::new(Task::Eggs, 1.0, 24, 3));
                g.add(8, LookAt::player(8.0));
                g.add(8, LookAround::default());
                match s {
                    S::Drowned => {
                        g.add(1, ToWater);
                        g.add(2, Ranged::new(1.0, 40, 40, 10.0, trident));
                        g.add(2, Melee { zombie: true, ..Melee::new(1.0) });
                        g.add(5, Errand::new(Task::Beach, 1.0, 8, 2));
                        g.add(6, SwimUp(false));
                        g.add(7, Stroll::new(1.0, 120));
                        g.add(1, Revenge::calling().sparing(|s| s == S::Drowned));
                        // By day it leaves those alone that are not in the water.
                        g.add(2, Hunt::when(|_, cx| !cx.day() || cx.foe(Who::Player).is_some_and(|f| f.wet)));
                        g.add(3, Hunt::of(|_, s| s.species == S::Axolotl, 10));
                    }
                    S::Frostbite => {
                        g.add(1, Ranged { stops: false, ..Ranged::new(1.0, 20, 40, 16.0, ice) });
                        g.add(2, Melee { zombie: true, every: 30, ..Melee::new(1.0) });
                        g.add(3, Stroll::new(1.0, 120));
                        g.add(1, Revenge::calling());
                        g.add(2, Hunt::player());
                    }
                    _ => {
                        g.add(3, Melee { zombie: true, ..Melee::new(1.0) });
                        g.add(6, Haunt::default());
                        g.add(7, Stroll::new(1.0, 120));
                        g.add(1, Revenge::calling());
                        g.add(2, Hunt::player());
                    }
                }
                // None of the dead swim: they walk along the bottom.
                g.add(3, Hunt::of(|_, s| matches!(s.species, S::Villager | S::WanderingTrader), 10).blind());
                g.add(3, Hunt::of(|_, s| s.species == S::IronGolem, 10));
                g.add(5, Hunt::of(|_, s| small_turtle(s), 10));
            }
            S::Skeleton | S::Stray | S::Bogged | S::Parched => {
                // `RestrictSunGoal`: their ways end where the sun begins, `Mob::go_to`.
                g.add(3, FleeSun);
                g.add(3, Avoid::new(|m, cx| danger(m, cx, 6.0, false, |s| s.species == S::Wolf), 1.0, 1.2));
                g.add(4, Bow { every: if matches!(s, S::Bogged | S::Parched) { 70 } else { 40 }, ..Default::default() });
                g.add(4, Melee::new(1.2));
                g.add(5, Stroll::new(1.0, 120));
                g.add(6, LookAt::player(8.0));
                g.add(6, LookAround::default());
                g.add(1, Revenge::new());
                g.add(2, Hunt::player());
                g.add(3, Hunt::of(|_, s| s.species == S::IronGolem, 10));
                g.add(3, Hunt::of(|_, s| small_turtle(s), 10));
            }
            S::Creeper => {
                g.add(1, Float);
                g.add(2, Swell);
                g.add(3, Avoid::new(|m, cx| danger(m, cx, 6.0, false, |s| s.species == S::Ocelot), 1.0, 1.2));
                g.add(3, Avoid::new(|m, cx| danger(m, cx, 6.0, false, |s| s.species == S::Cat), 1.0, 1.2));
                g.add(4, Melee::new(1.0));
                g.add(5, Stroll::new(0.8, 120));
                g.add(6, LookAt::player(8.0));
                g.add(6, LookAround::default());
                g.add(1, Hunt::player());
                g.add(2, Revenge::new());
            }
            S::Spider | S::CaveSpider => {
                g.add(1, Float);
                // Not from one that has rolled up.
                g.add(2, Avoid::new(|m, cx| danger(m, cx, 6.0, false, |s| s.species == S::Armadillo && !s.sits), 1.0, 1.2));
                g.add(3, Leap(0.4));
                g.add(4, Melee::after(1.0));
                g.add(5, Stroll::new(0.8, 120));
                g.add(6, LookAt::player(8.0));
                g.add(6, LookAround::default());
                g.add(1, Revenge::new());
                // `SpiderTargetGoal`: in the light it minds its own business.
                g.add(2, Hunt::when(|m, cx| brightness(m, cx) < 0.5));
                g.add(3, Dim(Hunt::of(|_, s| s.species == S::IronGolem, 10)));
            }
            S::Enderman => {
                g.add(0, Float);
                g.add(1, Freeze);
                g.add(2, Melee::new(1.0));
                g.add(7, Stroll::new(1.0, 120));
                g.add(8, LookAt::player(8.0));
                g.add(8, LookAround::default());
                g.add(10, LeaveBlock);
                g.add(11, TakeBlock);
                g.add(1, Stared { pending: false, wait: 0, far: 0 });
                g.add(2, Revenge::new());
            }
            S::Silverfish => {
                g.add(1, Float);
                g.add(3, WakeFriends);
                g.add(4, Melee::new(1.0));
                g.add(5, Burrow(None));
                g.add(1, Revenge::calling());
                g.add(2, Hunt::player());
            }
            S::Slime => {
                g.add(1, CubeFloat);
                g.add(2, CubeAttack(0));
                g.add(4, CubeTurn(0, 0.0));
                g.add(5, CubeHop);
                g.add(1, Hunt::when(|m, cx| (cx.player.at[1] - m.at[1]).abs() <= 4.0));
                g.add(3, Hunt::of(|_, s| s.species == S::IronGolem, 10));
            }
            S::SulfurCube => {
                g.add(1, CubeFloat);
                g.add(2, CubeTempt(0));
                g.add(3, CubeSeek);
                g.add(4, CubeTurn(0, 0.0));
                g.add(5, CubeHop);
            }
            S::Witch => {
                g.add(1, Float);
                g.add(2, Ranged::new(1.0, 60, 60, 10.0, potion));
                g.add(2, Stroll::new(1.0, 120));
                g.add(3, LookAt::player(8.0));
                g.add(3, LookAround::default());
                g.add(1, Revenge::new().sparing(S::raider));
                g.add(3, Hunt::player());
            }
            S::Phantom => {
                g.add(1, Strategy(0));
                g.add(2, Sweep(0));
                g.add(3, Circle::default());
                g.add(1, FromAbove(10));
            }
            S::Guardian | S::ElderGuardian => {
                g.add(4, Beam(0));
                g.add(5, Homeward { speed: 1.0, within: 16.0 });
                g.add(7, Paddle { speed: 1.0, every: if s == S::Guardian { 80 } else { 400 } });
                g.add(8, LookAt::player(8.0));
                g.add(8, LookAt { chance: 0.01, ..LookAt::others(12.0, |_, s| matches!(s.species, S::Guardian | S::ElderGuardian)) });
                g.add(9, LookAround::default());
                g.add(1, Hunt { player: Some(|m, cx| distance2(m.at, cx.player.at) > 9.0), ..Hunt::of(|m, s| matches!(s.species, S::Squid | S::GlowSquid | S::Axolotl) && distance2(m.at, s.at) > 9.0, 10) });
            }
            S::Pillager | S::Vindicator | S::Evoker => {
                g.add(0, Float);
                g.add(4, LongPatrol(0));
                let shuns: fn(&Mob, &Cx) -> Option<[f64; 3]> = |m, cx| danger(m, cx, 8.0, false, |s| s.species == S::Creaking);
                match s {
                    S::Pillager => {
                        g.add(1, Avoid::new(shuns, 1.0, 1.2));
                        g.add(2, HoldGround);
                        g.add(3, Crossbow::default());
                        g.add(9, LookAt { chance: 1.0, ..LookAt::player(15.0) });
                        g.add(10, LookAt::others(15.0, |_, _| true));
                    }
                    S::Vindicator => {
                        g.add(1, Avoid::new(shuns, 1.0, 1.2));
                        g.add(4, HoldGround);
                        g.add(5, Melee::new(1.0));
                        // `VindicatorJohnnyAttackGoal`.
                        g.add(4, Hunt { reach: true, every: 1, ..Hunt::of(|m, s| &*m.name == "Johnny" && !s.species.raider(), 1) });
                        g.add(9, LookAt { chance: 1.0, ..LookAt::player(3.0) });
                        g.add(10, LookAt::others(8.0, |_, _| true));
                    }
                    _ => {
                        g.add(1, Casting);
                        g.add(2, Avoid::new(|m, cx| danger(m, cx, 8.0, true, |_| false), 0.6, 1.0));
                        g.add(3, Avoid::new(shuns, 0.6, 1.0));
                        g.add(4, Spell::new(Magic::Vexes));
                        g.add(5, Spell::new(Magic::Fangs));
                        g.add(6, Spell::new(Magic::Wololo));
                        g.add(9, LookAt { chance: 1.0, ..LookAt::player(3.0) });
                        g.add(10, LookAt::others(8.0, |_, _| true));
                    }
                }
                g.add(8, Stroll::new(0.6, 120));
                g.add(1, Revenge::calling().sparing(S::raider));
                let memory = if s == S::Evoker { 300 } else { 60 };
                g.add(2, Hunt { memory, ..Hunt::player() });
                g.add(3, Hunt { sees: s == S::Vindicator, ..Hunt::of(|_, s| matches!(s.species, S::Villager | S::WanderingTrader), 10) });
                g.add(3, Hunt { sees: s != S::Evoker, ..Hunt::of(|_, s| s.species == S::IronGolem, 10) });
            }
            S::Vex => {
                g.add(0, Float);
                g.add(4, VexCharge);
                g.add(8, VexDrift);
                g.add(9, LookAt { chance: 1.0, ..LookAt::player(3.0) });
                g.add(10, LookAt::others(8.0, |_, _| true));
                g.add(1, Revenge::calling().sparing(S::raider));
                g.add(2, OwnersFoe);
                g.add(3, Hunt::player());
            }
            S::Ravager => {
                g.add(0, Float);
                g.add(4, LongPatrol(0));
                g.add(4, Melee::after(1.0));
                g.add(5, Stroll::new(0.4, 120));
                g.add(6, LookAt::player(6.0));
                g.add(10, LookAt::others(8.0, |_, _| true));
                g.add(2, Revenge::calling().sparing(S::raider));
                g.add(3, Hunt::player());
                g.add(4, Hunt::of(|_, s| matches!(s.species, S::Villager | S::WanderingTrader) && !s.baby, 10));
                g.add(4, Hunt::of(|_, s| s.species == S::IronGolem, 10));
            }
            S::Warden => {
                g.add(0, Float);
                g.add(1, deep::Lurk::default());
            }
            S::Breeze => {
                g.add(0, Float);
                g.add(1, deep::Gale::default());
                g.add(2, minds::Roam::new(0.6, 2, 0, 1));
                g.add(1, Hunt { player: Some(|_, _| true), every: 1, ..Hunt::of(|_, s| s.species == S::IronGolem, 1) });
                g.add(2, Revenge::new());
            }
            S::Creaking => {
                g.add(0, Float);
                g.add(1, Melee { every: 40, ..Melee::after(1.0) });
                g.add(2, minds::Roam::new(0.3, 2, 2, 1));
                g.add(3, LookAt::player(8.0));
            }
        }
        g
    }
}

// What only some want.

pub(super) fn middle(p: [i32; 3]) -> [f64; 3] {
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

/// `LlamaFollowCaravanGoal`: behind one that is led, or behind the last of those that follow it.
#[derive(Clone, Debug, Default)]
struct Caravan {
    speed: f32,
    wait: i32,
}
impl Goal for Caravan {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.leader.is_some() || m.owner.is_some() || m.tie.is_some() {
            return false;
        }
        let free = |o: &Seen| matches!(o.species, Species::Llama | Species::TraderLlama) && (o.at[1] - m.at[1]).abs() < 5.9 && !cx.others.iter().any(|t| t.leader == Some(o.id));
        let head = cx.nearest(m, 13.0, |o| o.leader.is_some() && free(o)).or_else(|| cx.nearest(m, 13.0, |o| o.led && free(o)));
        let Some(h) = head.filter(|h| distance2(m.at, h.at) >= 4.0) else { return false };
        // Somebody leads the first of them.
        let mut first = h;
        for _ in 0..9 {
            match first.leader.and_then(|l| cx.others.iter().find(|o| o.id == l)) {
                Some(n) => first = n,
                None => break,
            }
        }
        if !first.led {
            return false;
        }
        (m.leader, self.speed, self.wait) = (Some(h.id), 2.1, 0);
        true
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(h) = m.leader.and_then(|l| cx.others.iter().find(|o| o.id == l)) else { return false };
        if !h.led && h.leader.is_none() {
            return false;
        }
        if distance2(m.at, h.at) > 676.0 {
            if self.speed <= 3.0 {
                self.speed *= 1.2;
                self.wait = reduced(40);
                return true;
            }
            if self.wait == 0 {
                return false;
            }
        }
        self.wait = (self.wait - 1).max(0);
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(h) = m.leader.and_then(|l| cx.others.iter().find(|o| o.id == l)) {
            let (l, at) = (distance2(m.at, h.at).sqrt(), h.at);
            let k = (l - 2.0).max(0.0) / l.max(1e-3);
            m.go_to(cx, std::array::from_fn(|i| m.at[i] + (at[i] - m.at[i]) * k), 1, self.speed);
        }
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.leader = None;
        m.stop();
    }
}
/// `TraderLlamaDefendWanderingTraderGoal`.
#[derive(Clone, Debug)]
struct DefendTrader(i32);
impl Goal for DefendTrader {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some((who, at)) = m.owner.and_then(|t| cx.others.iter().find(|o| o.id == t)).and_then(|t| t.struck) else { return false };
        if at == self.0 || who == Who::Player && !cx.player.hunted || cx.foe(who).is_none_or(|f| !m.sees(cx.w, &f)) {
            return false;
        }
        (self.0, m.foe) = (at, Some(who));
        true
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        !m.is(flag::BIT) && keeps(m, cx, None, m.range as f64)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::BIT, false);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
    }
}
/// `RandomStandGoal`: a horse rears, the likelier the longer it has not.
#[derive(Clone, Debug)]
struct Rear(i32);
impl Default for Rear {
    fn default() -> Self {
        Self(-400)
    }
}
impl Goal for Rear {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0 += 1;
        if self.0 > 0 && m.random.int(1000) < self.0 {
            self.0 = -400;
            return m.random.int(10) == 0;
        }
        false
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.count[1] = 20;
        cx.events.push(m.cry(super::super::Cry::Idle));
    }
}

// Things to do at some block.

fn sandy(n: &str) -> bool {
    matches!(n, "sand" | "red_sand" | "suspicious_sand")
}
/// Whether it is within so many blocks of where it belongs.
fn at_home(m: &Mob, r: f64) -> bool {
    m.home.is_some_and(|h| distance2(m.at, h.map(|v| v as f64 + 0.5)) < r * r)
}

/// Those of `MoveToBlockGoal`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    /// `Rabbit.RaidGardenGoal`: ripe carrots.
    Garden,
    /// `Fox.FoxEatBerriesGoal`.
    Berries,
    /// `CatLieOnBlockGoal` and `CatSitOnBlockGoal`.
    Bed,
    Seat,
    /// `Zombie.ZombieAttackTurtleEggGoal`.
    Eggs,
    /// `Drowned.DrownedGoToBeachGoal`.
    Beach,
    /// `Turtle.TurtleGoToWaterGoal` and `TurtleLayEggGoal`.
    Water,
    Nest,
}
/// `MoveToBlockGoal`: the nearest block that will do, looked for from time to time.
#[derive(Clone, Debug)]
struct Errand {
    task: Task,
    speed: f32,
    h: i32,
    v: i32,
    from: i32,
    wait: i32,
    tries: i32,
    most: i32,
    /// How long it has been busy there.
    busy: i32,
    there: bool,
    at: [i32; 3],
}
impl Errand {
    fn new(task: Task, speed: f32, h: i32, v: i32) -> Self {
        Self { task, speed, h, v, from: 0, wait: 0, tries: 0, most: 0, busy: 0, there: false, at: [0; 3] }
    }
    fn fits(&self, cx: &Cx, p: [i32; 3]) -> bool {
        let above = || cx.w.block(p[0], p[1] + 1, p[2]) == Some(0);
        let property = |p: [i32; 3], n: &str| cx.w.block(p[0], p[1], p[2]).and_then(|id| cx.w.blocks().property(id, n));
        let n = cx.block(p);
        match self.task {
            Task::Garden => n == "farmland" && { let q = [p[0], p[1] + 1, p[2]]; cx.block(q) == "carrots" && property(q, "age") == Some("7") },
            Task::Berries => n == "sweet_berry_bush" && matches!(property(p, "age"), Some("2" | "3")) || n.starts_with("cave_vines") && property(p, "berries") == Some("true"),
            Task::Bed => n.ends_with("_bed") && above(),
            Task::Seat => above() && match n {
                "chest" => true,
                "furnace" => property(p, "lit") == Some("true"),
                _ => n.ends_with("_bed") && property(p, "part") != Some("head"),
            },
            Task::Eggs => n == "turtle_egg" && above() && cx.w.block(p[0], p[1] + 2, p[2]) == Some(0),
            Task::Beach => above() && cx.w.block(p[0], p[1] + 2, p[2]) == Some(0) && cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.solid()),
            Task::Water => n == "water",
            Task::Nest => above() && sandy(n),
        }
    }
    fn may(&self, m: &Mob, cx: &Cx) -> bool {
        match self.task {
            Task::Garden => m.count[3] <= 0,
            Task::Berries => !m.is(flag::SLEEP),
            Task::Bed => m.is(flag::TAME) && !m.is(flag::SIT | flag::REST),
            Task::Seat => m.is(flag::TAME) && !m.is(flag::SIT),
            Task::Eggs => true,
            Task::Beach => !cx.day() && m.wet && m.at[1] >= crate::blocks::SEA as f64 - 3.0,
            Task::Water => !m.wet && (m.baby() || !m.is(flag::HOMING | flag::EGG)),
            Task::Nest => m.is(flag::EGG) && at_home(m, 9.0),
        }
    }
    /// `findNearestBlock`: ring by ring, up and down by turns.
    fn find(&mut self, m: &Mob, cx: &Cx) -> bool {
        let o = m.at.map(|v| v.floor() as i32);
        // Most zombies have none about, and there are many zombies.
        if self.task == Task::Eggs && !cx.w.any([o[0] - self.h, o[1] - self.v - 1, o[2] - self.h], [o[0] + self.h, o[1] + self.v, o[2] + self.h], cx.w.blocks().eggs.clone()) {
            return false;
        }
        let mut y = self.from;
        while y <= self.v {
            for r in 0..self.h {
                for x in -r..=r {
                    let edge = x.abs() == r;
                    let mut z = -r;
                    while z <= r {
                        let p = [o[0] + x, o[1] + y - 1, o[2] + z];
                        if cx.w.block(p[0], p[1], p[2]) != Some(0) && self.fits(cx, p) {
                            self.at = p;
                            return true;
                        }
                        z += if edge || r == 0 { 1 } else { 2 * r };
                    }
                }
            }
            y = if y > 0 { -y } else { 1 - y };
        }
        false
    }
    /// Where it goes: on top of the block, or into it.
    fn place(&self) -> [i32; 3] {
        match self.task {
            Task::Water => self.at,
            _ => [self.at[0], self.at[1] + 1, self.at[2]],
        }
    }
}
impl Goal for Errand {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !self.may(m, cx) {
            return false;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return false;
        }
        // To look about so far is as much work as to look for a way.
        if cx.paths == 0 {
            return false;
        }
        cx.paths = cx.paths.saturating_sub(100);
        let found = self.find(m, cx);
        self.wait = match self.task {
            Task::Bed => 40,
            Task::Eggs if found => reduced(20),
            _ => reduced(200 + m.random.int(200)),
        };
        found
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        (match self.task {
            Task::Water => !m.wet && self.tries <= 1200,
            // It has set out; whether it arrives is up to its feet.
            Task::Garden => false,
            Task::Bed | Task::Seat => !m.is(flag::SIT),
            Task::Nest => self.may(m, cx),
            _ => true,
        }) && self.tries >= -self.most
            && self.tries <= 1200
            && self.fits(cx, self.at)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let n = m.random.int(1200) + 1200;
        (self.tries, self.busy, self.there, self.most) = (0, 0, false, m.random.int(n) + 1200);
        if self.task == Task::Berries {
            m.set(flag::SIT, false);
        }
        if self.task == Task::Water && m.baby() {
            self.speed = 2.0;
        }
        m.go_to(cx, middle(self.place()), 0, self.speed);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        match self.task {
            Task::Bed => m.set(flag::REST, false),
            Task::Seat => m.set(flag::POSE, false),
            _ => {}
        }
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let to = self.place();
        let near = match self.task {
            Task::Berries => 2.0,
            Task::Eggs => 1.14,
            Task::Garden => 1.0,
            _ => 1.0,
        };
        self.there = distance2(m.at, to.map(|v| v as f64 + 0.5)) < near * near;
        if self.there {
            self.tries -= 1;
        } else {
            self.tries += 1;
            if self.tries % if self.task == Task::Water { 160 } else if self.task == Task::Berries { 100 } else { 40 } == 0 {
                m.go_to(cx, middle(to), 0, self.speed);
            }
        }
        self.act(m, cx);
    }
}
impl Errand {
    fn act(&mut self, m: &mut Mob, cx: &mut Cx) {
        let p = self.at;
        match self.task {
            Task::Bed => m.set(flag::REST, self.there),
            Task::Seat => m.set(flag::POSE, self.there),
            Task::Garden => {
                m.look_at([p[0] as f64 + 0.5, p[1] as f64 + 1.0, p[2] as f64 + 0.5], 10.0, 40.0);
                if self.there {
                    // `RaidGardenGoal.tick`: it bites off one age.
                    cx.events.push(Event::Put { at: [p[0], p[1] + 1, p[2]], name: "carrots[age=6]".into(), loud: false });
                    cx.events.push(Event::Scraps { of: "carrots", at: [p[0] as f64 + 0.5, p[1] as f64 + 1.3, p[2] as f64 + 0.5], spread: 0.3, count: 20 });
                    m.count[3] = 40;
                    self.busy = 1;
                }
            }
            Task::Berries => {
                if !self.there {
                    if m.random.float() < 0.05 {
                        m.say("entity.fox.sniff", cx.events);
                    }
                    return;
                }
                self.busy += 1;
                if self.busy <= 40 {
                    return;
                }
                let bush = cx.block(p) == "sweet_berry_bush";
                let ripe = cx.w.block(p[0], p[1], p[2]).and_then(|id| cx.w.blocks().property(id, "age")) == Some("3");
                let name = cx.w.block(p[0], p[1], p[2]).and_then(|id| cx.w.blocks().alter(id, &[if bush { ("age", "1") } else { ("berries", "false") }])).map(|id| cx.w.blocks().names[id as usize].clone());
                let Some(name) = name else { return };
                let mut n = if bush { 1 + m.random.int(2) + ripe as i32 } else { 1 };
                let what = if bush { "sweet_berries" } else { "glow_berries" };
                if bush && m.held.is_none() {
                    (m.held, m.count[0]) = (Thing::named(what), 0);
                    n -= 1;
                }
                if n > 0 {
                    cx.events.push(Event::Drop { name: what, count: n as u8, at: p.map(|v| v as f64 + 0.5) });
                }
                m.say(if bush { "block.sweet_berry_bush.pick_berries" } else { "block.cave_vines.pick_berries" }, cx.events);
                cx.events.push(Event::Put { at: p, name: name.to_string(), loud: false });
            }
            Task::Eggs => {
                // `RemoveBlockGoal`: it jumps on them until they are gone.
                if !self.there {
                    return;
                }
                m.velocity[1] = if self.busy % 2 == 0 { -0.3 } else { 0.3 };
                if self.busy % 6 == 0 {
                    m.say("entity.zombie.destroy_egg", cx.events);
                }
                self.busy += 1;
                if self.busy > 61 {
                    cx.events.push(Event::Put { at: p, name: "air".into(), loud: true });
                    m.say("entity.turtle.egg_break", cx.events);
                }
            }
            Task::Nest => {
                // `count[0]` is `layEggCounter`.
                if m.wet || !self.there {
                    return;
                }
                if m.count[0] < 1 {
                    m.set(flag::LAYING, true);
                    m.count[0] = 0;
                } else if m.count[0] > 200 {
                    m.say("entity.turtle.lay_egg", cx.events);
                    cx.events.push(Event::Put { at: [p[0], p[1] + 1, p[2]], name: format!("turtle_egg[eggs={},hatch=0]", 1 + m.random.int(4)), loud: false });
                    m.set(flag::EGG | flag::LAYING, false);
                    (m.count[0], m.love) = (0, 600);
                }
                if m.is(flag::LAYING) {
                    m.count[0] += 1;
                }
            }
            Task::Beach | Task::Water => {}
        }
    }
}
/// `StrollThroughVillageGoal`: a fox goes nearer to a village at night.
#[derive(Clone, Debug)]
struct ThroughVillage(i32);
impl ThroughVillage {
    fn may(m: &Mob) -> bool {
        !m.is(flag::SLEEP | flag::SIT | flag::DEFENDS) && m.foe.is_none()
    }
}
impl Goal for ThroughVillage {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if cx.day() || m.random.int(reduced(self.0)) != 0 || cx.paths == 0 || !Self::may(m) || village::sections(cx, m.at.map(|v| v.floor() as i32)) > 6 {
            return false;
        }
        somewhere_by(m, cx, 15, 7, |_, p| -village::sections(cx, p) as f32).is_some_and(|to| m.go_to(cx, to, 0, 1.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav() && Self::may(m)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        clear_fox(m);
    }
}
/// `MoveThroughVillageGoal`: the dead go from one bed, bell and workplace to the next at night.
#[derive(Clone, Debug, Default)]
struct Haunt {
    to: [i32; 3],
    visited: Vec<[i32; 3]>,
}
impl Goal for Haunt {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.visited.len() > 15 {
            self.visited.remove(0);
        }
        let here = m.at.map(|v| v.floor() as i32);
        if cx.day() || cx.paths == 0 || village::sections(cx, here) > 6 {
            return false;
        }
        let new: Vec<[i32; 3]> = village::used(cx).filter(|p| !self.visited.contains(p)).collect();
        let apart = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).pow(2)).sum::<i32>();
        let near = |p: [i32; 3]| new.iter().copied().filter(|q| apart(p, *q) <= 100).min_by_key(|q| apart(p, *q));
        let way = somewhere_by(m, cx, 15, 7, |_, p| near(p).filter(|_| village::sections(cx, p) <= 1).map_or(f32::NEG_INFINITY, |q| -apart(q, here) as f32));
        let Some(to) = way.and_then(|p| near(p.map(|v| v.floor() as i32))) else { return false };
        self.to = to;
        m.go_to(cx, middle(to), 0, 1.0) || ahead_to(m, cx, 10, 7, middle(to), PI / 2.0).is_some_and(|p| m.go_to(cx, p, 0, 1.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav() && distance2(m.at, middle(self.to)) > (m.width() as f64 + 4.0).powi(2)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.idle_nav() || distance2(m.at, middle(self.to)) < 16.0 {
            self.visited.push(self.to);
        }
        m.stop();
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
/// What a fox was at before is over.
fn clear_fox(m: &mut Mob) {
    m.set(flag::INTERESTED | flag::CROUCH | flag::SIT | flag::SLEEP | flag::DEFENDS | flag::PLANTED, false);
}
/// `Fox.isPathClear`.
fn clear_way(m: &Mob, cx: &Cx, to: [f64; 3]) -> bool {
    (0..6).all(|i| {
        let k = i as f64 / 6.0;
        (1..4).all(|y| {
            let p = [m.at[0] + (to[0] - m.at[0]) * k, m.at[1] + y as f64, m.at[2] + (to[2] - m.at[2]) * k].map(|v| v.floor() as i32);
            cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.boxes.is_empty())
        })
    })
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
        !m.is(flag::SLEEP | flag::CROUCH | flag::INTERESTED) && !m.jump && wary_prey(m, cx).is_some_and(|f| distance2(m.at, f.at) > 36.0)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::SIT | flag::PLANTED, false);
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        let ready = m.foe.and_then(|w| cx.foe(w)).filter(|f| clear_way(m, cx, f.at));
        m.set(flag::CROUCH | flag::INTERESTED, ready.is_some());
        if let Some(f) = ready {
            m.stop();
            m.look_at(f.eye, 10.0, 40.0);
        }
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.look_at(f.eye, 10.0, 40.0);
        if distance2(m.at, f.at) <= 36.0 {
            m.set(flag::CROUCH | flag::INTERESTED, true);
            m.stop();
        } else {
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
        if m.v[1] < 5.0 {
            return false;
        }
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return false };
        // `getMotionDirection` and `getDirection`: only at one that does not go another way than it looks.
        let clear = clear_way(m, cx, f.at);
        if !clear {
            m.set(flag::CROUCH | flag::INTERESTED, false);
        }
        clear
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some() && (m.velocity[1].powi(2) >= 0.05 || m.pitch.abs() >= 15.0 || !m.on_ground) && !m.is(flag::PLANTED)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.set(flag::POUNCE, true);
        m.set(flag::INTERESTED, false);
        if let Some(f) = m.foe.and_then(|w| cx.foe(w)) {
            m.look_at(f.eye, 60.0, 30.0);
            let d: [f64; 3] = std::array::from_fn(|i| f.at[i] - m.at[i]);
            let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-3);
            m.velocity = [m.velocity[0] + (d[0] / l * 0.8) as f32, m.velocity[1] + 0.9, m.velocity[2] + (d[2] / l * 0.8) as f32];
            m.on_ground = false;
        }
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::POUNCE | flag::CROUCH | flag::INTERESTED, false);
        m.v[1] = 0.0;
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let f = m.foe.and_then(|w| cx.foe(w));
        if let Some(f) = f {
            m.look_at(f.eye, 60.0, 30.0);
        }
        let v = m.velocity;
        if v[1] * v[1] < 0.03 && m.pitch != 0.0 {
            m.pitch *= 0.8;
        } else {
            let (flat, up) = (v[0].hypot(v[2]), v[1]);
            let l = flat.hypot(up);
            if l > 1e-5 {
                m.pitch = -up.signum() * (flat / l).acos().to_degrees();
            }
        }
        let snow = || {
            let p = m.at.map(|v| (v + 0.01).floor() as i32);
            cx.block(p) == "snow"
        };
        if let Some(f) = f.filter(|f| distance2(m.at, f.at) <= 4.0) {
            strike(m, &f, cx);
        } else if m.pitch > 0.0 && m.on_ground && snow() {
            (m.pitch, m.foe) = (60.0, None);
            m.set(flag::PLANTED, true);
        }
    }
}
fn open_sky(cx: &Cx, p: [i32; 3]) -> bool {
    cx.w.light(p[0], p[1], p[2]).0 == 15
}
/// `Fox.SeekShelterGoal`: out of thunder, and into the shade by day.
#[derive(Clone, Debug)]
struct Shelter(i32);
impl Goal for Shelter {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.is(flag::SLEEP) || m.foe.is_some() {
            return false;
        }
        let p = m.at.map(|v| v.floor() as i32);
        if !(cx.thunder && open_sky(cx, p)) {
            if self.0 > 0 {
                self.0 -= 1;
                return false;
            }
            self.0 = 100;
            if !cx.day() || !open_sky(cx, p) || village::is_village(cx, m.at) {
                return false;
            }
        }
        hide(m, cx).is_some_and(|to| m.go_to(cx, to, 0, 1.25))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        clear_fox(m);
    }
}
/// `FleeSunGoal.getHidePos`.
pub(super) fn hide(m: &mut Mob, cx: &Cx) -> Option<[f64; 3]> {
    let p = m.at.map(|v| v.floor() as i32);
    (0..10).find_map(|_| {
        let q = [p[0] + m.random.int(20) - 10, p[1] + m.random.int(6) - 3, p[2] + m.random.int(20) - 10];
        (!open_sky(cx, q) && worth(m, cx, q) < 0.0 && path::kind(cx.w, q[0], q[1], q[2]) == path::Kind::Walkable).then(|| middle(q))
    })
}
/// `Fox.FoxAlertableEntitiesSelector`: who keeps it from its rest.
fn alerted(m: &Mob, cx: &Cx) -> bool {
    let near = |at: [f64; 3]| (at[0] - m.at[0]).abs() < 12.4 && (at[2] - m.at[2]).abs() < 12.4 && (at[1] - m.at[1]).abs() < 6.7 && distance2(at, m.at) < 144.0;
    let p = cx.player;
    p.alive && p.hunted && !p.sneaks && !m.is(flag::TAME) && near(p.at)
        || cx.others.iter().any(|o| {
            o.id != m.id
                && near(o.at)
                && match o.species {
                    Species::Fox => false,
                    Species::Wolf | Species::Cat | Species::Parrot => !o.tame,
                    _ => true,
                }
        })
}
/// `Fox.SleepGoal`: by day where the sky does not see it, and nobody is near.
#[derive(Clone, Debug)]
struct FoxSleep(i32);
impl FoxSleep {
    fn may(&mut self, m: &Mob, cx: &Cx) -> bool {
        if self.0 > 0 {
            self.0 -= 1;
            return false;
        }
        let p = [m.at[0], m.at[1] + m.height() as f64, m.at[2]].map(|v| v.floor() as i32);
        cx.day() && !open_sky(cx, p) && worth(m, cx, p) >= 0.0 && !alerted(m, cx)
    }
}
impl Goal for FoxSleep {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.ahead == 0.0 && m.side == 0.0 && (self.may(m, cx) || m.is(flag::SLEEP))
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.may(m, cx)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::SIT | flag::CROUCH | flag::INTERESTED, false);
        m.set(flag::SLEEP, true);
        m.stop();
        m.moving = Move::Wait;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = m.random.int(70);
        clear_fox(m);
    }
}
/// `Fox.PerchAndSearchGoal`: how many looks are left, how long the one now lasts and which way it goes.
#[derive(Clone, Debug)]
struct FoxSit(i32, i32, [f64; 2]);
impl FoxSit {
    fn look(&mut self, m: &mut Mob) {
        let a = m.random.double() * std::f64::consts::TAU;
        self.2 = [a.cos(), a.sin()];
        self.1 = reduced(80 + m.random.int(20));
    }
}
impl Goal for FoxSit {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.struck.is_none() && m.random.float() < 0.02 && !m.is(flag::SLEEP | flag::POUNCE | flag::CROUCH) && m.foe.is_none() && m.idle_nav() && !alerted(m, cx)
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.look(m);
        self.0 = 2 + m.random.int(3);
        m.set(flag::SIT, true);
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::SIT, false);
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        self.1 -= 1;
        if self.1 <= 0 {
            self.0 -= 1;
            self.look(m);
        }
        let e = m.eye();
        m.look_at([e[0] + self.2[0], e[1], e[2] + self.2[1]], 10.0, 40.0);
    }
}
/// `Fox.FoxSearchForItemsGoal`.
#[derive(Clone, Debug)]
struct SeekFood;
impl Goal for SeekFood {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.held.is_none() && m.foe.is_none() && m.struck.is_none() && !m.is(flag::SLEEP | flag::SIT | flag::PLANTED) && m.random.int(reduced(10)) == 0 && cx.lying.iter().any(|l| distance2(l.at, m.at) < 64.0)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.can_use(m, cx)
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        towards_thing(m, cx, 1.2, |_| true);
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        towards_thing(m, cx, 1.2, |_| true);
    }
}
/// Goes for something on the ground; what it does when it gets there is its own affair, `ways::picks`.
fn towards_thing(m: &mut Mob, cx: &mut Cx, speed: f32, is: impl Fn(super::super::Ware) -> bool) -> bool {
    let at = cx.lying.iter().filter(|l| is(l.ware)).map(|l| (distance2(l.at, m.at), l.at)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|n| n.0 < 100.0);
    at.is_some_and(|(_, at)| m.go_to(cx, at, 0, speed))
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
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // It gets up for one who is in trouble close by.
        m.is(flag::TAME) && m.is(flag::SIT) && !m.wet && m.on_ground && !(distance2(m.at, cx.player.at) < 144.0 && cx.bane.is_some())
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.is(flag::SIT)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        m.set(flag::POSE, true);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::POSE, false);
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
        m.is(flag::TAME) && !m.is(flag::SIT) && m.mount.is_none() && m.tie.is_none() && cx.player.alive && distance2(m.at, cx.player.at) >= self.far * self.far
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        !m.idle_nav() && !m.is(flag::SIT) && m.mount.is_none() && m.tie.is_none() && distance2(m.at, cx.player.at) > self.near * self.near
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.wait = 0;
        m.go_to(cx, cx.player.at, 1, 1.0);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let far = distance2(m.at, cx.player.at) >= 144.0;
        if !far {
            m.look_at(cx.player.eye, 10.0, 40.0);
        }
        self.wait -= 1;
        if self.wait > 0 {
            return;
        }
        self.wait = reduced(10);
        if far {
            come_to_owner(m, cx);
        } else {
            m.go_to(cx, cx.player.at, 1, 1.0);
        }
    }
}
/// `TamableAnimal.tryToTeleportToOwner`: to some free place around the player.
pub(crate) fn come_to_owner(m: &mut Mob, cx: &mut Cx) {
    let to = cx.player.at.map(|v| v.floor() as i32);
    for _ in 0..10 {
        let (x, z) = (m.random.int(7) - 3, m.random.int(7) - 3);
        if x.abs() < 2 && z.abs() < 2 {
            continue;
        }
        let p = [to[0] + x, to[1] + m.random.int(3) - 1, to[2] + z];
        let flies = m.species == Species::Parrot;
        if path::kind(cx.w, p[0], p[1], p[2]) == path::Kind::Walkable && (flies || !cx.block([p[0], p[1] - 1, p[2]]).ends_with("_leaves")) && super::super::room(cx.w, m.species, 1.0, p) {
            m.at = middle(p);
            m.velocity = [0.0; 3];
            return m.stop();
        }
    }
}
/// `BegGoal`: a wolf tilts its head at one who has a bone or meat.
#[derive(Clone, Debug)]
struct Beg(i32);
impl Beg {
    fn wants(m: &Mob, cx: &Cx) -> bool {
        cx.player.alive && distance2(m.at, cx.player.at) <= 64.0 && cx.player.holds.is_some_and(|t| m.eats(t.name) || t.name == "bone")
    }
}
impl Goal for Beg {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        Self::wants(m, cx)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 > 0 && Self::wants(m, cx)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 = reduced(40 + m.random.int(40));
        m.set(flag::INTERESTED, true);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::INTERESTED, false);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.look_at(cx.player.eye, 10.0, 40.0);
        self.0 -= 1;
    }
}
/// `OcelotAttackGoal`: cats creep up on their prey and run the last of the way.
#[derive(Clone, Debug, Default)]
struct Pet {
    wait: i32,
}
impl Goal for Pet {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(m.at, f.at) <= 225.0)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.look_at(f.eye, 30.0, 30.0);
        let reach = (m.width() as f64 * 2.0).powi(2);
        let d = distance2(m.at, f.at);
        let speed = if d > reach && d < 16.0 { 1.33 } else if d < 225.0 { 0.6 } else { 0.8 };
        m.nav.speed = speed;
        if m.age % 4 == 0 || m.idle_nav() {
            m.go_to(cx, f.at, 0, speed);
        }
        self.wait = (self.wait - 1).max(0);
        if d <= reach && self.wait == 0 {
            self.wait = 20;
            strike(m, &f, cx);
        }
    }
}
/// `Parrot.ParrotWanderGoal.getTreePos`: on top of leaves or a trunk near by.
pub(super) fn perch(m: &mut Mob, cx: &Cx) -> Option<[f64; 3]> {
    let o = m.at.map(|v| v.floor() as i32);
    (-3..=3).flat_map(|z| (-6..=6).flat_map(move |y| (-3..=3).map(move |x| [o[0] + x, o[1] + y, o[2] + z]))).find(|p| {
        let empty = |y: i32| cx.w.block(p[0], y, p[2]) == Some(0);
        *p != o && empty(p[1]) && empty(p[1] + 1) && !empty(p[1] - 1) && {
            let n = cx.block([p[0], p[1] - 1, p[2]]);
            n.ends_with("_leaves") || n.ends_with("_log") || n.ends_with("_wood")
        }
    }).map(middle)
}
/// `FollowMobGoal`: parrots keep some other mob company.
#[derive(Clone, Debug)]
struct Tag {
    who: Option<u32>,
    wait: i32,
}
impl Goal for Tag {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.who = cx.nearest(m, 8.0, |o| o.species != m.species).map(|o| o.id);
        self.who.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        !m.idle_nav() && cx.others.iter().any(|o| Some(o.id) == self.who && distance2(o.at, m.at) > 9.0)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.wait = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(o) = cx.others.iter().find(|o| Some(o.id) == self.who).copied() else { return };
        m.look_at([o.at[0], o.at[1] + o.eye as f64, o.at[2]], 10.0, 40.0);
        self.wait -= 1;
        if self.wait > 0 {
            return;
        }
        self.wait = reduced(10);
        let d = distance2(m.at, o.at);
        if d > 9.0 {
            m.go_to(cx, o.at, 1, 1.0);
        } else {
            m.stop();
            // Too close: it makes room.
            if d <= 3.0 {
                let to = [2.0 * m.at[0] - o.at[0], m.at[1], 2.0 * m.at[2] - o.at[2]];
                m.go_to(cx, to, 1, 1.0);
            }
        }
    }
}

// Pandas. `count[0]` is a sneeze, `count[1]` a roll, `count[2]` unhappiness, `count[3]` a meal; `EATS` goes with the last.

/// `Panda.canPerformAction`.
pub(super) fn at_ease(m: &Mob, cx: &Cx) -> bool {
    !m.is(flag::REST | flag::SIT) && m.count[3] == 0 && m.count[1] == 0 && !(m.look == 2 && cx.thunder)
}
/// `Panda.PandaBreedGoal`: without bamboo near there is no love, and that makes it sad.
pub(super) fn content(m: &mut Mob, cx: &mut Cx) -> bool {
    if m.species != Species::Panda {
        return true;
    }
    if m.count[2] != 0 {
        return false;
    }
    let p = m.at.map(|v| v.floor() as i32);
    if (0..3).any(|y| (-7..=7).any(|x| (-7..=7).any(|z| cx.block([p[0] + x, p[1] + y, p[2] + z]) == "bamboo"))) {
        return true;
    }
    if m.count[4] <= m.age {
        (m.count[2], m.count[4]) = (32, m.age + 600);
        m.look_at(cx.player.eye, 10.0, 40.0);
    }
    false
}
fn bamboo(t: super::super::Ware) -> bool {
    matches!(t.name, "bamboo" | "cake")
}
/// `Panda.PandaSitGoal`: sits down with something to eat. The number is when it may do so again.
#[derive(Clone, Debug)]
struct PandaSit(i32);
impl PandaSit {
    fn settle(m: &mut Mob) {
        if !m.wet {
            m.stop();
            m.set(flag::SIT, true);
        }
    }
}
impl Goal for PandaSit {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.0 > m.age || m.baby() || m.wet || !at_ease(m, cx) || m.count[2] > 0 {
            return false;
        }
        m.carries != 0 || cx.lying.iter().any(|l| bamboo(l.ware) && distance2(l.at, m.at) < 45.0)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.wet && (m.look == 1 || m.random.int(reduced(600)) != 1) && m.random.int(reduced(2000)) != 1
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        if m.carries == 0 {
            towards_thing(m, cx, 1.2, bamboo);
        } else {
            Self::settle(m);
        }
        self.0 = 0;
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        if m.carries != 0 {
            cx.events.push(Event::Spill { item: std::mem::take(&mut m.carries), at: m.at });
            self.0 = m.age + 20 * (10 + m.random.int(if m.look == 1 { 50 } else { 150 }));
        }
        m.set(flag::SIT, false);
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        if !m.is(flag::SIT) && m.carries != 0 {
            Self::settle(m);
        }
    }
}
/// `Panda.PandaLieOnBackGoal`: the lazy ones.
#[derive(Clone, Debug)]
struct PandaBack(i32);
impl Goal for PandaBack {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 < m.age && m.look == 1 && at_ease(m, cx) && m.random.int(reduced(400)) == 1
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.wet && m.is(flag::REST) && m.random.int(reduced(2000)) != 1
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::REST, true);
        self.0 = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::REST, false);
        self.0 = m.age + 200;
    }
}
/// `Panda.PandaSneezeGoal`.
#[derive(Clone, Debug)]
struct PandaSneeze;
impl Goal for PandaSneeze {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.baby() && at_ease(m, cx) && (m.look == 5 && m.random.int(reduced(500)) == 1 || m.random.int(reduced(6000)) == 1)
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.count[0] = 1;
        m.say("entity.panda.pre_sneeze", cx.events);
    }
}
/// `Panda.PandaRollGoal`.
#[derive(Clone, Debug)]
struct PandaRoll;
impl Goal for PandaRoll {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !(m.baby() || m.look == 3) || !m.on_ground || !at_ease(m, cx) {
            return false;
        }
        // Down a step it always does.
        let (s, c) = m.yaw.to_radians().sin_cos();
        let step = |v: f32| if v.abs() > 0.5 { v.signum() as i32 } else { 0 };
        let p = m.at.map(|v| v.floor() as i32);
        cx.w.block(p[0] + step(-s), p[1] - 1, p[2] + step(c)) == Some(0) || m.look == 3 && m.random.int(reduced(60)) == 1 || m.random.int(reduced(500)) == 1
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.count[1] = 1;
    }
}

// Of the water.

/// `Turtle.TurtleGoHomeGoal`: back to where it was hatched, with eggs always.
#[derive(Clone, Debug, Default)]
struct ToHome {
    tries: i32,
    stuck: bool,
}
impl Goal for ToHome {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.baby() && (m.is(flag::EGG) || m.random.int(reduced(700)) == 0 && !at_home(m, 64.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !at_home(m, 7.0) && !self.stuck && self.tries <= reduced(600)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        *self = Self::default();
        m.set(flag::HOMING, true);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::HOMING, false);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(h) = m.home.map(middle) else { return };
        let near = at_home(m, 16.0);
        self.tries += near as i32;
        if !m.idle_nav() || cx.paths == 0 {
            return;
        }
        let mut to = ahead_to(m, cx, 16, 3, h, PI / 10.0).or_else(|| ahead_to(m, cx, 8, 7, h, PI / 2.0));
        if !near && to.is_some_and(|p| cx.block(p.map(|v| v.floor() as i32)) != "water") {
            to = ahead_to(m, cx, 16, 5, h, PI / 2.0);
        }
        match to {
            Some(to) => _ = m.go_to(cx, to, 0, 1.0),
            None => self.stuck = true,
        }
    }
}
/// `Turtle.TurtleTravelGoal`: far through the sea, to nowhere in particular.
#[derive(Clone, Debug)]
struct Travel(bool);
impl Goal for Travel {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.wet && !m.is(flag::HOMING | flag::EGG)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav() && !self.0 && !m.is(flag::HOMING | flag::EGG) && m.love == 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        let mut d = [m.random.int(1025) - 512, m.random.int(9) - 4, m.random.int(1025) - 512];
        if d[1] as f64 + m.at[1] > crate::blocks::SEA as f64 - 1.0 {
            d[1] = 0;
        }
        m.mark = Some(std::array::from_fn(|i| m.at[i].floor() as i32 + d[i]));
        self.0 = false;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.mark = None;
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(to) = m.mark.map(middle) else {
            self.0 = true;
            return;
        };
        if m.idle_nav() && cx.paths > 0 {
            match ahead_to(m, cx, 16, 3, to, PI / 10.0).or_else(|| ahead_to(m, cx, 8, 7, to, PI / 2.0)) {
                Some(p) => _ = m.go_to(cx, p, 0, 1.0),
                None => self.0 = true,
            }
        }
    }
}
/// `Squid.SquidRandomMovementGoal`: `aim` is the way it pushes itself.
#[derive(Clone, Debug)]
struct Drift;
impl Goal for Drift {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.idle > 100 {
            m.aim = [0.0; 3];
        } else if m.random.int(reduced(50)) == 0 || !m.wet || m.aim == [0.0; 3] || m.aim.iter().any(|v| v.abs() > 100.0) {
            let a = m.random.float() * TAU;
            m.aim = [(a.cos() * 0.2) as f64, (-0.1 + m.random.float() * 0.2) as f64, (a.sin() * 0.2) as f64];
        }
    }
}
/// `Squid.SquidFleeGoal`.
#[derive(Clone, Debug)]
struct Jet;
impl Goal for Jet {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.wet && m.struck.and_then(|s| cx.foe(s)).is_some_and(|f| distance2(m.at, f.at) < 100.0)
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.struck.and_then(|s| cx.foe(s)) else { return };
        let mut d: [f64; 3] = std::array::from_fn(|i| m.at[i] - f.at[i]);
        let there: [i32; 3] = std::array::from_fn(|i| (m.at[i] + d[i]).floor() as i32);
        let air = cx.w.block(there[0], there[1], there[2]) == Some(0);
        if !air && !cx.w.info(there[0], there[1], there[2]).is_some_and(|i| i.fluid && !i.lava) {
            return;
        }
        let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        let much = if l > 5.0 { 3.0 - (l - 5.0) / 5.0 } else { 3.0 };
        if l > 0.0 && much > 0.0 {
            d = d.map(|v| v * much);
        }
        if air {
            d[1] = 0.0;
        }
        m.aim = d.map(|v| v / 20.0);
    }
}
/// `Pufferfish.PufferfishPuffGoal`.
#[derive(Clone, Debug)]
struct Puff;
/// Everybody but its neighbours in the sea, `not_scary_for_pufferfish`.
pub(in crate::mobs) fn frightens(s: Species) -> bool {
    use Species as S;
    !matches!(s, S::Turtle | S::Guardian | S::ElderGuardian | S::Cod | S::Pufferfish | S::Salmon | S::TropicalFish | S::Dolphin | S::Squid | S::GlowSquid | S::Tadpole | S::Nautilus | S::ZombieNautilus | S::SulfurCube)
}
impl Goal for Puff {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let (w, h) = (m.width() as f64 / 2.0 + 2.0, m.height() as f64);
        let near = |at: [f64; 3], wide: f32, tall: f32| {
            let r = w + wide as f64 / 2.0;
            (at[0] - m.at[0]).abs() < r && (at[2] - m.at[2]).abs() < r && at[1] < m.at[1] + h + 2.0 && at[1] + tall as f64 > m.at[1] - 2.0
        };
        let p = cx.player;
        p.alive && p.hunted && near(p.at, 0.6, 1.8) || cx.others.iter().any(|o| near(o.at, o.width, o.height) && frightens(o.species))
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        (m.count[0], m.count[1]) = (1, 0);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.count[0] = 0;
    }
}
/// `FollowFlockLeaderGoal`: one of a shoal goes before, the others after it.
#[derive(Clone, Debug)]
struct Flock {
    wait: i32,
}
impl Goal for Flock {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if cx.others.iter().any(|o| o.leader == Some(m.id)) {
            return false;
        }
        if m.leader.is_some_and(|l| cx.others.iter().any(|o| o.id == l)) {
            return true;
        }
        m.leader = None;
        if self.wait > 0 {
            self.wait -= 1;
            return false;
        }
        self.wait = reduced(200 + m.random.int(200) % 20);
        // One that has some behind it already, and room for more, or else the first that follows nobody.
        let most = if m.species == Species::Salmon { 5 } else { 8 };
        let near = |o: &&Seen| o.id != m.id && o.species == m.species && distance2(o.at, m.at) < 70.0;
        let behind = |id: u32| cx.others.iter().filter(|o| o.leader == Some(id)).count();
        let known = cx.others.iter().filter(near).find(|o| (1..most - 1).contains(&behind(o.id)));
        m.leader = known.or_else(|| cx.others.iter().filter(near).filter(|o| o.leader.is_none() && o.id < m.id).min_by_key(|o| o.id)).map(|o| o.id);
        m.leader.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.leader.and_then(|l| cx.others.iter().find(|o| o.id == l)).is_some_and(|o| distance2(o.at, m.at) <= 121.0)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.wait = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.leader = None;
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.wait -= 1;
        if self.wait <= 0 {
            self.wait = reduced(10);
            if let Some(o) = m.leader.and_then(|l| cx.others.iter().find(|o| o.id == l)) {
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
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        m.moving = Move::Wait;
        if m.wet {
            m.velocity[1] += 0.05;
        }
    }
}
/// `TryFindLiquidGoal`: stranded, it makes for water beside it.
#[derive(Clone, Debug)]
struct BackToWater;
impl Goal for BackToWater {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.on_ground && !m.wet
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let o = m.at.map(|v| v.floor() as i32);
        let place = (-2..=2).flat_map(|x| (-2..=0).flat_map(move |y| (-2..=2).map(move |z| [o[0] + x, o[1] + y, o[2] + z]))).find(|p| cx.block(*p) == "water");
        if let Some(p) = place {
            let d = [(p[0] as f64 + 0.5 - m.at[0]) as f32, (p[2] as f64 + 0.5 - m.at[2]) as f32];
            let l = d[0].hypot(d[1]).max(0.1);
            (m.velocity[0], m.velocity[2]) = (m.velocity[0] + d[0] / l * 0.1, m.velocity[2] + d[1] / l * 0.1);
        }
    }
}
/// `Dolphin.DolphinSwimToTreasureGoal`: fed, it leads to a wreck or a ruin near by, `mark`.
#[derive(Clone, Debug)]
struct Treasure(bool);
impl Treasure {
    fn there(m: &Mob) -> bool {
        m.mark.is_some_and(|t| distance2(m.at, [t[0] as f64 + 0.5, m.at[1], t[2] as f64 + 0.5]) < 16.0)
    }
}
impl Goal for Treasure {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.is(flag::FED) && m.air >= 100
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.mark.is_some() && !Self::there(m) && !self.0 && m.air >= 100
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.stop();
        m.mark = cx.w.treasure(m.at.map(|v| v.floor() as i32));
        self.0 = m.mark.is_none();
        cx.events.push(Event::Dust { dust: Bit::Happy, at: m.at, spread: 0.6, count: 7 });
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.mark.is_none() || Self::there(m) || self.0 {
            m.set(flag::FED, false);
            m.mark = None;
        }
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(t) = m.mark.map(middle) else { return };
        if !m.idle_nav() || cx.paths == 0 {
            return;
        }
        match ahead_to(m, cx, 16, 1, t, PI / 8.0).or_else(|| ahead_to(m, cx, 8, 4, t, PI / 2.0)).or_else(|| ahead_to(m, cx, 8, 5, t, PI / 2.0)) {
            Some(p) => {
                m.look_at(p, 30.0, 1.0);
                m.go_to(cx, p, 0, 1.3);
            }
            None => self.0 = true,
        }
    }
}
/// `Dolphin.DolphinSwimWithPlayerGoal`, which makes them faster.
#[derive(Clone, Debug)]
struct SwimAlong;
impl Goal for SwimAlong {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        cx.player.alive && cx.player.swims && distance2(m.at, cx.player.at) < 100.0 && m.foe != Some(Who::Player)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        cx.player.alive && cx.player.swims && distance2(m.at, cx.player.at) < 256.0
    }
    fn start(&mut self, _: &mut Mob, cx: &mut Cx) {
        cx.events.push(Event::Grace);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.look_at(cx.player.eye, 30.0, 1.0);
        if distance2(m.at, cx.player.at) < 6.25 {
            m.stop();
        } else {
            m.go_to(cx, cx.player.at, 1, 4.0);
        }
        if m.random.int(6) == 0 {
            cx.events.push(Event::Grace);
        }
    }
}
/// `FollowPlayerRiddenEntityGoal`: dolphins catch up with a boat and swim before it.
#[derive(Clone, Debug, Default)]
struct Escort {
    wait: i32,
    leads: bool,
}
impl Escort {
    fn sails(cx: &Cx) -> bool {
        let v = cx.player.velocity;
        cx.player.alive && cx.player.sails && v[0] * v[0] + v[2] * v[2] > 1e-5
    }
}
impl Goal for Escort {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let r = m.width() as f64 / 2.0 + 5.7;
        Self::sails(cx) && (0..3).all(|i| (cx.player.at[i] - m.at[i]).abs() < r)
    }
    fn can_continue(&mut self, _: &mut Mob, cx: &mut Cx) -> bool {
        Self::sails(cx)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        *self = Self::default();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.go(if self.leads { 0.01 } else { 0.015 });
        self.wait -= 1;
        if self.wait > 0 || cx.paths == 0 {
            return;
        }
        self.wait = reduced(10);
        let (p, v) = (cx.player.at, cx.player.velocity);
        // Along the axis it goes.
        let way = if v[0].abs() > v[2].abs() { [v[0].signum() as f64, 0.0] } else { [0.0, v[2].signum() as f64] };
        let far = distance2(m.at, p).sqrt();
        let by = if self.leads { 10.0 } else { -1.0 };
        m.go_to(cx, [p[0] + way[0] * by, p[1] - 1.0, p[2] + way[1] * by], 1, 1.0);
        if if self.leads { far > 12.0 } else { far < 4.0 } {
            (self.wait, self.leads) = (0, !self.leads);
        }
    }
}
/// `DolphinJumpGoal`: the flag tells whether it has been in the water since it took off.
#[derive(Clone, Debug)]
struct DolphinJump(bool);
impl DolphinJump {
    /// `getMotionDirection`: along the axis it looks.
    fn way(m: &Mob) -> [i32; 2] {
        let (s, c) = m.yaw.to_radians().sin_cos();
        if s.abs() > c.abs() { [-s.signum() as i32, 0] } else { [0, c.signum() as i32] }
    }
}
impl Goal for DolphinJump {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.int(reduced(10)) != 0 {
            return false;
        }
        let (way, p) = (Self::way(m), m.at.map(|v| v.floor() as i32));
        [0, 1, 4, 5, 6, 7].into_iter().all(|d| {
            let (x, z) = (p[0] + way[0] * d, p[2] + way[1] * d);
            cx.block([x, p[1], z]) == "water" && cx.w.block(x, p[1] + 1, z) == Some(0) && cx.w.block(x, p[1] + 2, z) == Some(0)
        })
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        (m.velocity[1].powi(2) >= 0.03 || m.pitch == 0.0 || m.pitch.abs() >= 10.0 || !m.wet) && !m.on_ground
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        let way = Self::way(m);
        m.velocity = [m.velocity[0] + way[0] as f32 * 0.6, m.velocity[1] + 0.7, m.velocity[2] + way[1] as f32 * 0.6];
        m.stop();
        self.0 = false;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.pitch = 0.0;
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if !self.0 && m.wet {
            self.0 = true;
            m.say("entity.dolphin.jump", cx.events);
        }
        let v = m.velocity;
        if v[1] * v[1] < 0.03 && m.pitch != 0.0 {
            m.pitch *= 0.8;
        } else if v.iter().map(|v| v * v).sum::<f32>() > 1e-10 {
            m.pitch = (-v[1]).atan2(v[0].hypot(v[2])).to_degrees();
        }
    }
}
/// `Dolphin.MoveToItemGoal` and `PlayWithItemsGoal`: what lies in the water is a toy.
#[derive(Clone, Debug)]
struct Toys(i32);
impl Toys {
    fn near(m: &Mob, cx: &Cx) -> Option<[f64; 3]> {
        cx.lying.iter().filter(|l| distance2(l.at, m.at) < 81.0 && cx.block(l.at.map(|v| v.floor() as i32)) == "water").map(|l| l.at).next()
    }
}
impl Goal for Toys {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0 <= m.age && Self::near(m, cx).is_some()
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(at) = Self::near(m, cx) {
            m.go_to(cx, at, 0, 1.2);
            m.say("entity.dolphin.play", cx.events);
        }
        self.0 = 0;
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        if toss(m, cx) {
            self.0 = m.age + m.random.int(100);
        }
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(at) = Self::near(m, cx) {
            m.go_to(cx, at, 0, 1.2);
        }
    }
}
#[derive(Clone, Debug)]
struct Toss;
impl Goal for Toss {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.held.is_some()
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        toss(m, cx);
    }
}
fn toss(m: &mut Mob, cx: &mut Cx) -> bool {
    let Some(t) = m.held.take() else { return false };
    let (s, c) = m.yaw.to_radians().sin_cos();
    cx.events.push(Event::Drop { name: t.name(), count: 1, at: [m.at[0] - s as f64 * 1.2, m.at[1], m.at[2] + c as f64 * 1.2] });
    true
}

// Of the land.


// Bees and allays. `home` is a bee's hive and `mark` the flower it knows; `count[0]` how many plants it has helped,
// `count[3]` how long it keeps out of the hive, `count[4]` and `count[5]` how long it looks for no hive and no flower,
// and `count[6]` for how long it has had no nectar.

fn hive(n: &str) -> bool {
    matches!(n, "bee_nest" | "beehive")
}
/// `Bee.wantsToEnterHive`.
fn heads_home(m: &Mob, cx: &Cx) -> bool {
    m.count[3] <= 0
        && !m.is(flag::STUNG | flag::DANCE)
        && m.foe.is_none()
        && (m.is(flag::NECTAR) || m.count[6] > 3600 || !cx.day() || cx.rain)
        && !m.home.is_some_and(|h| (-1..=1).any(|x| (-1..=1).any(|y| (-1..=1).any(|z| cx.w.info(h[0] + x, h[1] + y, h[2] + z).is_some_and(|i| i.kind == crate::blocks::Kind::Fire)))))
}
fn from_hive(m: &Mob, r: f64) -> bool {
    m.home.is_some_and(|h| distance2(m.at, h.map(|v| v as f64 + 0.5)) < r * r)
}
/// `Bee.pathfindRandomlyTowards`.
fn wander_to(m: &mut Mob, cx: &mut Cx, to: [i32; 3]) {
    if cx.paths == 0 {
        return;
    }
    let p = m.at.map(|v| v.floor() as i32);
    let far = (0..3).map(|i| (to[i] - p[i]).abs()).sum::<i32>();
    let (h, v) = if far < 15 { ((far / 2).max(1), (far / 2).max(1)) } else { (6, 8) };
    let lift = if to[1] - p[1] > 2 { 4.0 } else if to[1] - p[1] < -2 { -4.0 } else { 0.0 };
    let from = m.at;
    // The way is chosen from a little above or below.
    m.at[1] += lift;
    let next = ahead_to(m, cx, h, v, middle(to), PI / 10.0);
    m.at = from;
    if let Some(n) = next {
        m.go_to(cx, n, 1, 1.0);
    }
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
        m.anger == 0 && from_hive(m, 2.0) && heads_home(m, cx) && m.home.is_some_and(|h| hive(cx.block(h)))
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
/// `Bee.BeeLocateHiveGoal`: the nearest within twenty blocks that has room.
#[derive(Clone, Debug)]
struct FindHive;
impl Goal for FindHive {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.anger == 0 && m.count[4] == 0 && m.home.is_none() && heads_home(m, cx)
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        false
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.count[4] = 200;
        let near = cx.hives.iter().filter(|h| h.1 < 3).map(|h| (distance2(m.at, h.0.map(f64::from)), h.0)).filter(|h| h.0 < 400.0);
        m.home = near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|h| h.1);
    }
}
/// `Bee.BeeGoToHiveGoal`: for how long it has been on its way, and how often without getting on.
#[derive(Clone, Debug, Default)]
struct ToHive {
    time: i32,
    failed: i32,
}
impl Goal for ToHive {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.anger == 0 && from_hive(m, 48.0) && !from_hive(m, 2.0) && heads_home(m, cx) && m.home.is_some_and(|h| hive(cx.block(h)))
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        *self = Self::default();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(h) = m.home else { return };
        self.time += 1;
        if self.time > reduced(2400) || self.failed > 3 {
            (m.home, m.count[4]) = (None, 200);
            return;
        }
        if !m.idle_nav() || cx.paths == 0 {
            return;
        }
        if !from_hive(m, 16.0) {
            wander_to(m, cx, h);
            return;
        }
        // Where the hive opens there is room; it stands beside the block, not in it.
        let to = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [-1, 0, 0], [0, -1, 0]].map(|d| [h[0] + d[0], h[1] + d[1], h[2] + d[2]]).into_iter().find(|p| cx.w.block(p[0], p[1], p[2]) == Some(0));
        if !m.go_to(cx, middle(to.unwrap_or(h)), 1, 1.0) {
            self.failed += 1;
        }
    }
}
/// `Bee.BeeGoToKnownFlowerGoal`.
#[derive(Clone, Debug)]
struct ToFlower(i32);
impl Goal for ToFlower {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.anger == 0 && m.count[6] > 600 && m.mark.is_some_and(|f| distance2(m.at, f.map(f64::from)) > 4.0)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.mark else { return };
        self.0 += 1;
        if self.0 > reduced(2400) || distance2(m.at, f.map(f64::from)) > 48.0 * 48.0 {
            (m.mark, m.count[5]) = (None, 20 + m.random.int(41));
        } else if m.idle_nav() {
            wander_to(m, cx, f);
        }
    }
}
/// `Bee.BeeGrowCropGoal`.
#[derive(Clone, Debug)]
struct HelpCrops;
impl Goal for HelpCrops {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.anger == 0 && m.count[0] < 10 && m.random.float() >= 0.3 && m.is(flag::NECTAR) && m.home.is_some()
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if m.random.int(reduced(30)) != 0 {
            return;
        }
        let p = m.at.map(|v| v.floor() as i32);
        for d in 1..=2 {
            let at = [p[0], p[1] - d, p[2]];
            if let Some(name) = ways::older(cx, at) {
                cx.events.push(Event::Put { at, name, loud: false });
                cx.events.push(Event::Dust { dust: Bit::Happy, at: at.map(|v| v as f64 + 0.5), spread: 0.5, count: 15 });
                m.count[0] += 1;
            }
        }
    }
}
/// `Bee.BeePollinateGoal`: hovers over a flower until it has its nectar. `DANCE` tells that it is at it.
#[derive(Clone, Debug, Default)]
struct Pollinate {
    hover: Option<[f64; 3]>,
    time: i32,
    done: i32,
    hummed: i32,
}
impl Goal for Pollinate {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.anger > 0 || m.count[5] > 0 || m.is(flag::NECTAR) || cx.rain || cx.paths == 0 {
            return false;
        }
        // `findBlocksInBoxByManhattanDistance`: the nearest by steps.
        let o = m.at.map(|v| v.floor() as i32);
        let mut best: Option<(i32, [i32; 3])> = None;
        for y in -5i32..=5 {
            for x in -5i32..=5 {
                for z in -5i32..=5 {
                    let far = x.abs() + y.abs() + z.abs();
                    let p = [o[0] + x, o[1] + y, o[2] + z];
                    if best.is_none_or(|b| far < b.0) && cx.w.block(p[0], p[1], p[2]) != Some(0) && blooms(cx, p) {
                        best = Some((far, p));
                    }
                }
            }
        }
        match best {
            Some((_, p)) if m.go_to(cx, p.map(|v| v as f64 + 0.5), 1, 1.2) => {
                m.mark = Some(p);
                true
            }
            _ => {
                m.count[5] = 20 + m.random.int(41);
                false
            }
        }
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.anger == 0 && m.is(flag::DANCE) && m.mark.is_some() && !cx.rain && (self.done <= 400 || m.random.float() < 0.2)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        *self = Self::default();
        m.set(flag::DANCE, true);
        m.count[6] = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if self.done > 400 {
            m.set(flag::NECTAR, true);
            m.count[0] = 0;
        }
        m.set(flag::DANCE, false);
        m.count[5] = 200;
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(p) = m.mark else { return };
        self.time += 1;
        if self.time > 600 || self.time % 20 == 0 && !blooms(cx, p) {
            (m.mark, m.count[5]) = (None, 200);
            m.set(flag::DANCE, false);
            return;
        }
        let over = [p[0] as f64 + 0.5, p[1] as f64 + 0.6, p[2] as f64 + 0.5];
        let mut goes = true;
        if distance2(m.at, over) > 1.0 {
            self.hover = Some(over);
            // As far as its way leads it, that is; then straight on.
            if !m.idle_nav() {
                return;
            }
        } else {
            let hover = *self.hover.get_or_insert(over);
            if distance2(m.at, hover) <= 0.01 {
                if m.random.int(25) == 0 {
                    let mut r = || (m.random.float() * 2.0 - 1.0) as f64 / 3.0;
                    self.hover = Some([over[0] + r(), over[1], over[2] + r()]);
                    m.stop();
                } else {
                    goes = false;
                }
                m.look_at(over, 10.0, 40.0);
            }
            self.done += 1;
            if m.random.float() < 0.05 && self.done > self.hummed + 60 {
                self.hummed = self.done;
                m.say("entity.bee.pollinate", cx.events);
            }
        }
        if goes && let Some(h) = self.hover {
            m.stop();
            (m.moving, m.speed) = (Move::To(h), 0.35);
        }
    }
}
/// `Bee.attractsBees`: flowers that are not under water, and of the tall ones the upper half.
fn blooms(cx: &Cx, p: [i32; 3]) -> bool {
    let n = cx.block(p);
    Species::Bee.kind().food.contains(&n) && (n != "sunflower" || cx.w.block(p[0], p[1], p[2]).and_then(|id| cx.w.blocks().property(id, "half")) == Some("upper"))
}

// Villages.

/// `MoveTowardsRestrictionGoal`: back to where it belongs.
#[derive(Clone, Debug)]
struct Homeward {
    speed: f32,
    within: f64,
}
impl Goal for Homeward {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(h) = m.home.filter(|h| distance2(m.at, h.map(f64::from)) >= self.within * self.within) else { return false };
        if cx.paths == 0 {
            return false;
        }
        ahead_to(m, cx, 16, 7, middle(h), PI / 2.0).is_some_and(|to| m.go_to(cx, to, 0, self.speed))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}
/// `WanderingTrader.WanderToPositionGoal`: to the meeting place or the player it came for, `mark`.
#[derive(Clone, Debug)]
struct WanderTo;
impl Goal for WanderTo {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.mark.is_some_and(|t| distance2(m.at, t.map(|v| v as f64 + 0.5)) >= 4.0)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.mark = None;
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(t) = m.mark.map(middle).filter(|_| m.idle_nav()) else { return };
        let l = distance2(m.at, t).sqrt();
        let k = if l > 10.0 { 10.0 / l } else { 1.0 };
        m.go_to(cx, std::array::from_fn(|i| m.at[i] + (t[i] - m.at[i]) * k), 1, 0.35);
    }
}
/// `UseItemGoal` of the wandering trader: a potion that hides him at dusk, and milk at dawn. `count[3]` is how long he
/// still drinks, `SCARED` that he is not to be seen.
#[derive(Clone, Debug)]
struct DrinkUp;
impl Goal for DrinkUp {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        cx.day() == m.is(flag::SCARED)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.count[3] > 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.count[3] = 32;
        m.held = Thing::named(if m.is(flag::SCARED) { "milk_bucket" } else { "potion" });
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.held = None;
        let hidden = !m.is(flag::SCARED);
        m.set(flag::SCARED, hidden);
        m.say(if hidden { "entity.wandering_trader.disappeared" } else { "entity.wandering_trader.reappeared" }, cx.events);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.count[3] -= 1;
        if m.count[3] % 4 == 0 {
            m.say(if m.holds("potion") { "entity.wandering_trader.drink_potion" } else { "entity.wandering_trader.drink_milk" }, cx.events);
        }
    }
}
/// `MoveTowardsTargetGoal` of the golem.
#[derive(Clone, Debug)]
struct Towards;
impl Goal for Towards {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)).filter(|f| distance2(m.at, f.at) <= 1024.0) else { return false };
        cx.paths > 0 && ahead_to(m, cx, 16, 7, f.at, PI / 2.0).is_some_and(|to| m.go_to(cx, to, 0, 0.9))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav() && m.foe.is_some()
    }
}
/// `MoveBackToVillageGoal`.
#[derive(Clone, Debug)]
struct BackToVillage;
impl Goal for BackToVillage {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let here = m.at.map(|v| v.floor() as i32);
        if m.random.int(reduced(10)) != 0 || cx.paths == 0 || !(2..=8).contains(&village::sections(cx, here)) {
            return false;
        }
        // `findSectionClosestToVillage`: two sections nearer.
        let to = village::used(cx).min_by(|a, b| distance2(middle(*a), m.at).total_cmp(&distance2(middle(*b), m.at))).map(middle);
        to.and_then(|to| ahead_to(m, cx, 10, 7, to, PI / 2.0)).is_some_and(|to| m.go_to(cx, to, 0, 0.6))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}
/// `GolemRandomStrollInVillageGoal`: more often than not towards somebody or something of the village.
#[derive(Clone, Debug)]
struct Patrol;
impl Goal for Patrol {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.int(reduced(240)) != 0 {
            return false;
        }
        let mut to = None;
        if m.random.float() >= 0.3 {
            // To one who would like a golem about, or to a place of theirs; whichever comes first of the two.
            let here = m.at.map(|v| v.floor() as i32);
            let people: Vec<[f64; 3]> = cx.others.iter().filter(|o| o.species == Species::Villager && o.wants_golem && (0..3).all(|i| (o.at[i] - m.at[i]).abs() < 33.0)).map(|o| o.at).collect();
            let places: Vec<[f64; 3]> = village::used(cx).filter(|p| (0..3).all(|i| ((p[i] >> 4) - (here[i] >> 4)).abs() <= 2)).map(middle).collect();
            let (first, then) = if m.random.float() < 0.7 { (people, places) } else { (places, people) };
            let all = if first.is_empty() { then } else { first };
            if !all.is_empty() {
                let t = all[m.random.int(all.len() as i32) as usize];
                to = ahead_to(m, cx, 10, 7, t, PI / 2.0);
            }
        }
        to.or_else(|| somewhere(m, cx, 10, 7, None)).is_some_and(|to| m.go_to(cx, to, 0, 0.6))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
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
        if !cx.day() || m.random.int(8000) != 0 {
            return false;
        }
        m.leader = cx.nearest(m, 9.0, |o| o.species == Species::Villager).map(|o| o.id);
        m.leader.is_some()
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = reduced(400);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        (m.count[1], m.leader) = (0, None);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        m.count[1] = self.0 * 2;
        if let Some(o) = m.leader.and_then(|l| cx.others.iter().find(|o| o.id == l)) {
            m.look_at([o.at[0], o.at[1] + o.eye as f64, o.at[2]], 30.0, 30.0);
        }
    }
}

// Of the dead and the drowned.

/// `Drowned.DrownedGoToWaterGoal`: by day back into the water.
#[derive(Clone, Debug)]
struct ToWater;
impl Goal for ToWater {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.wet || !cx.day() {
            return false;
        }
        let o = m.at.map(|v| v.floor() as i32);
        let to = (0..10).find_map(|_| {
            let p = [o[0] + m.random.int(20) - 10, o[1] + 2 - m.random.int(8), o[2] + m.random.int(20) - 10];
            (cx.block(p) == "water").then_some(p)
        });
        to.is_some_and(|p| m.go_to(cx, middle(p), 0, 1.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}
/// `Drowned.DrownedSwimUpGoal`: at night up to the shallows. `HOMING` is `searchingForLand`.
#[derive(Clone, Debug)]
struct SwimUp(bool);
impl Goal for SwimUp {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        !cx.day() && m.wet && m.at[1] < crate::blocks::SEA as f64 - 2.0
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.can_use(m, cx) && !self.0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::HOMING, true);
        self.0 = false;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::HOMING, false);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let top = crate::blocks::SEA as f64 - 1.0;
        if m.at[1] < top && m.idle_nav() && cx.paths > 0 {
            match ahead_to(m, cx, 4, 8, [m.at[0], top, m.at[2]], PI) {
                Some(p) => _ = m.go_to(cx, p, 0, 1.0),
                None => self.0 = true,
            }
        }
    }
}
/// `Drowned.okTarget`.
pub(super) fn fair_game(m: &Mob, cx: &Cx) -> bool {
    m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| !cx.day() || f.wet)
}
/// Only in the dark.
#[derive(Clone, Debug)]
struct Dim(Hunt);
impl Goal for Dim {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        brightness(m, cx) < 0.5 && self.0.can_use(m, cx)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.0.can_continue(m, cx)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0.start(m, cx);
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0.stop(m, cx);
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
/// `EnderMan.EndermanLookForPlayerGoal`: whether it still has to make up its mind, for how long, and how long its foe has
/// been far away.
#[derive(Clone, Debug)]
struct Stared {
    pending: bool,
    wait: i32,
    far: i32,
}
impl Stared {
    fn provoked(m: &Mob, cx: &Cx) -> bool {
        cx.player.alive && cx.player.hunted && (m.angry_at == Some(Who::Player) || cx.player.mask != "carved_pumpkin" && stared_at(m, cx, 64.0, 0.025))
    }
}
impl Goal for Stared {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.pending = distance2(m.at, cx.player.at) <= (m.range as f64).powi(2) && Self::provoked(m, cx) && cx.foe(Who::Player).is_some_and(|f| m.sees(cx.w, &f));
        self.pending
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.pending {
            if !Self::provoked(m, cx) {
                return false;
            }
            m.look_at(cx.player.eye, 10.0, 10.0);
            return true;
        }
        m.foe == Some(Who::Player) && cx.player.alive && cx.player.hunted
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        (self.wait, self.far) = (reduced(5), 0);
        if m.age >= m.count[2] {
            m.count[2] = m.age + 400;
            m.say("entity.enderman.stare", cx.events);
        }
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
        self.pending = false;
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if self.pending {
            self.wait -= 1;
            if self.wait <= 0 {
                (self.pending, m.foe) = (false, Some(Who::Player));
            }
            return;
        }
        // It is behind one when one looks at it from close by, and comes nearer when one is far.
        let d = distance2(m.at, cx.player.at);
        if stared_at(m, cx, 1e3, 0.025) {
            if d < 16.0 {
                ways::teleport(m, cx, None);
            }
            self.far = 0;
        } else if d > 256.0 {
            self.far += 1;
            if self.far > reduced(30) && ways::teleport(m, cx, Some(cx.player.eye)) {
                self.far = 0;
            }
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
/// `enderman_holdable`.
fn portable(n: &str) -> bool {
    matches!(
        n,
        "dirt" | "coarse_dirt" | "rooted_dirt" | "mud" | "muddy_mangrove_roots" | "moss_block" | "pale_moss_block" | "grass_block" | "podzol" | "mycelium" | "sand" | "red_sand" | "gravel" | "brown_mushroom" | "red_mushroom" | "tnt" | "cactus" | "cactus_flower" | "clay" | "pumpkin" | "carved_pumpkin" | "melon"
            | "dandelion" | "open_eyeblossom" | "closed_eyeblossom" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "red_tulip" | "orange_tulip" | "white_tulip" | "pink_tulip" | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "wither_rose" | "torchflower"
    )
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
        let p = [m.at[0] - 2.0 + m.random.double() * 4.0, m.at[1] + m.random.double() * 3.0, m.at[2] - 2.0 + m.random.double() * 4.0].map(|v| v.floor() as i32);
        let Some(id) = cx.w.block(p[0], p[1], p[2]) else { return };
        // The first thing on the way there, at its own height.
        let from = [m.at[0].floor() + 0.5, p[1] as f64 + 0.5, m.at[2].floor() + 0.5];
        let to = p.map(|v| v as f64 + 0.5);
        let first = (0..=16).map(|i| std::array::from_fn(|k| (from[k] + (to[k] - from[k]) * i as f64 / 16.0).floor() as i32)).find(|q: &[i32; 3]| cx.w.info(q[0], q[1], q[2]).is_some_and(|i| !i.reach.is_empty()));
        if portable(cx.block(p)) && first == Some(p) {
            m.carries = id;
            cx.events.push(Event::Put { at: p, name: "air".into(), loud: false });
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
        if cx.w.block(p[0], p[1], p[2]) == Some(0) && cx.w.info(p[0], p[1] - 1, p[2]).is_some_and(|i| i.solid() && i.block != "bedrock") && !cx.others.iter().any(|o| o.id != m.id && o.at.map(|v| v.floor() as i32) == p) {
            let name = cx.w.blocks().names[m.carries as usize].clone();
            m.carries = 0;
            cx.events.push(Event::Put { at: p, name: name.to_string(), loud: false });
        }
    }
}
/// `InfestedBlock.isCompatibleHostBlock`.
pub(super) fn infests(n: &str) -> bool {
    matches!(n, "stone" | "cobblestone" | "stone_bricks" | "mossy_stone_bricks" | "cracked_stone_bricks" | "chiseled_stone_bricks" | "deepslate")
}
/// `Silverfish.SilverfishWakeUpFriendsGoal`: struck, it wakes those in the stone around it. `count[0]` counts down.
#[derive(Clone, Debug)]
struct WakeFriends;
impl Goal for WakeFriends {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.count[0] > 0
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.count[0] -= 1;
        if m.count[0] > 0 {
            return;
        }
        let p = m.at.map(|v| v.floor() as i32);
        // Out from the middle, by turns to either side.
        let out = |most: i32| (0..=2 * most).map(|i: i32| if i % 2 == 0 { -i / 2 } else { i / 2 + 1 }).filter(move |v| v.abs() <= most);
        for (y, x, z) in out(5).flat_map(|y| out(10).flat_map(move |x| out(10).map(move |z| (y, x, z)))) {
            let at = [p[0] + x, p[1] + y, p[2] + z];
            if cx.w.block(at[0], at[1], at[2]) != Some(0) && cx.block(at).starts_with("infested_") {
                cx.events.push(Event::Put { at, name: "air".into(), loud: true });
                if m.random.int(2) == 0 {
                    return;
                }
            }
        }
    }
}
/// `Silverfish.SilverfishMergeWithStoneGoal`: into the stone beside it, or else a stroll.
#[derive(Clone, Debug)]
struct Burrow(Option<[i32; 3]>);
impl Goal for Burrow {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.foe.is_some() || !m.idle_nav() {
            return false;
        }
        self.0 = None;
        if m.random.int(reduced(10)) == 0 {
            let d = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]][m.random.int(6) as usize];
            let p: [i32; 3] = std::array::from_fn(|i| (m.at[i] + if i == 1 { 0.5 } else { 0.0 }).floor() as i32 + d[i]);
            if infests(cx.block(p)) {
                self.0 = Some(p);
                return true;
            }
        }
        m.idle < 100 && m.random.int(reduced(10)) == 0 && somewhere(m, cx, 10, 7, None).is_some_and(|to| m.go_to(cx, to, 0, 1.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.0.is_none() && !m.idle_nav()
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(p) = self.0 {
            let name = format!("infested_{}", cx.block(p));
            cx.events.push(Event::Put { at: p, name: name.to_string(), loud: false });
            cx.events.push(Event::Dust { dust: Bit::Poof, at: m.at, spread: 0.3, count: 8 });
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
        JUMP | MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.wet || m.lava > 0.0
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
            // `lookAt`: ten degrees at a time.
            m.v[2] = super::super::toward(m.yaw, facing(m.at, f.at).0, 10.0);
            m.count[2] = (m.might > 0.0) as i32;
        }
    }
}
/// How long it keeps the way it goes now, and that way.
#[derive(Clone, Debug)]
struct CubeTurn(i32, f32);
impl Goal for CubeTurn {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_none() && (m.on_ground || m.wet || m.lava > 0.0)
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        self.0 -= 1;
        if self.0 <= 0 {
            (self.0, self.1) = (reduced(40 + m.random.int(60)), m.random.int(360) as f32);
        }
        (m.v[2], m.count[2]) = (self.1, 0);
    }
}
/// `SulfurCube.SulfurCubeTemptGoal`: comes for a block it could swallow, small ones for slime.
#[derive(Clone, Debug)]
struct CubeTempt(i32);
impl Goal for CubeTempt {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.0 > 0 {
            self.0 -= 1;
            return false;
        }
        cx.player.alive && distance2(m.at, cx.player.at) <= 100.0 && cx.player.holds.is_some_and(|t| if m.size <= 1 { t.name == "slime_ball" } else { t.whole })
    }
    fn stop(&mut self, _: &mut Mob, _: &mut Cx) {
        self.0 = reduced(100);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if distance2(m.at, cx.player.at) < 1.0 {
            m.moving = Move::Wait;
        } else {
            (m.v[2], m.count[2]) = (super::super::toward(m.yaw, facing(m.at, cx.player.at).0, 10.0), 1);
        }
    }
}
/// `SulfurCube.SulfurCubeSearchForItemsGoal`. `count[3]` is `pickupTimer`.
#[derive(Clone, Debug)]
struct CubeSeek;
impl CubeSeek {
    fn near(m: &Mob, cx: &Cx) -> Option<[f64; 3]> {
        cx.lying.iter().filter(|l| distance2(l.at, m.at) < 81.0 && l.ware.whole).map(|l| (distance2(l.at, m.at), l.at)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|l| l.1)
    }
}
impl Goal for CubeSeek {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.size > 1 && m.count[3] <= 0 && m.carries == 0 && Self::near(m, cx).is_some()
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(at) = Self::near(m, cx) {
            (m.v[2], m.count[2]) = (super::super::toward(m.yaw, facing(m.at, at).0, 10.0), 1);
        }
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
        m.mount.is_none()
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
            let y = f.at[1].floor() as i32 + 20 + m.random.int(20);
            m.home = Some([f.at[0].floor() as i32, if y < crate::blocks::SEA { crate::blocks::SEA + 1 } else { y }, f.at[2].floor() as i32]);
        }
    }
}
impl Goal for Strategy {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| m.sees(cx.w, &f))
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 = reduced(10);
        m.set(flag::CHARGE, false);
        Self::above(m, cx);
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        // Ten blocks and more above whatever is under its place.
        let up = 10 + m.random.int(20);
        if let Some(h) = &mut m.home {
            let hi = cx.w.heights().1;
            let top = (cx.w.heights().0..hi).rev().find(|&y| cx.w.block(h[0], y, h[2]).is_some_and(|b| b != 0));
            h[1] = top.map_or(h[1], |t| t + 1 + up);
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
/// `Phantom.PhantomAttackPlayerTargetGoal`: looks down from time to time.
#[derive(Clone, Debug)]
struct FromAbove(i32);
impl Goal for FromAbove {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.0 > 0 {
            self.0 -= 1;
            return false;
        }
        self.0 = reduced(60);
        let p = cx.player;
        let near = p.alive && p.hunted && (p.at[0] - m.at[0]).abs() < 16.8 && (p.at[2] - m.at[2]).abs() < 16.8 && distance2(m.at, p.at) <= if p.sneaks { 51.2f64.powi(2) } else { 4096.0 };
        if near && cx.foe(Who::Player).is_some_and(|f| m.sees(cx.w, &f)) {
            m.foe = Some(Who::Player);
            return true;
        }
        false
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| m.sees(cx.w, &f))
    }
}
/// `Phantom.PhantomSweepAttackGoal`: when it looks about for cats again.
#[derive(Clone, Debug)]
struct Sweep(i32);
impl Goal for Sweep {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some() && m.is(flag::CHARGE)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.foe.is_none() || !m.is(flag::CHARGE) {
            return false;
        }
        if m.age > self.0 {
            // Cats keep them off.
            self.0 = m.age + 20;
            if let Some(c) = cx.nearest(m, 16.0, |o| o.species == Species::Cat) {
                cx.events.push(Event::Sound { sound: crate::sound::Sound::Named("entity.cat.hiss"), at: c.at, high: 1.0 });
                return false;
            }
        }
        true
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
        m.set(flag::CHARGE, false);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.aim = [f.at[0], f.at[1] + f.height as f64 * 0.5, f.at[2]];
        if touches(m, &f, 0.2) {
            m.set(flag::CHARGE, false);
            if m.sees(cx.w, &f) {
                strike(m, &f, cx);
            }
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
        if m.random.int(reduced(450)) == 0 {
            self.angle = m.random.float() * TAU;
            self.next(m);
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
        // `randomStrollGoal.trigger`.
        m.count[1] = 1;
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
            // Magic and a blow at once: the greater of the two is what is felt.
            cx.events.push(Event::Hurt { who: f.who, damage: m.might, from: m.at, by: m.id, ill: None, push: 0.0 });
            m.foe = None;
        }
        m.count[0] = self.0.max(0);
        m.aim = f.eye;
    }
}

// Illagers. `PATROLS` tells that they are on their way through the land, `mark` where to; the one with `color` 1 leads.

/// `PatrollingMonster.LongDistancePatrolGoal`. The number is until when it rests after losing its way.
#[derive(Clone, Debug)]
struct LongPatrol(i32);
impl Goal for LongPatrol {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.is(flag::PATROLS) && m.foe.is_none() && m.mark.is_some() && m.age >= self.0
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(t) = m.mark.filter(|_| m.idle_nav() && cx.paths > 0) else { return };
        let leads = m.color == 1;
        let mates = |o: &&Seen| o.id != m.id && o.species.raider() && distance2(o.at, m.at) < 280.0;
        if !cx.others.iter().any(|o| mates(&o)) {
            m.set(flag::PATROLS, false);
            return;
        }
        if leads && distance2(m.at, [t[0] as f64 + 0.5, m.at[1], t[2] as f64 + 0.5]) < 100.0 {
            m.mark = Some([m.at[0] as i32 - 500 + m.random.int(1000), t[1], m.at[2] as i32 - 500 + m.random.int(1000)]);
            return;
        }
        // Ten blocks on, not straight towards it.
        let d = [m.at[0] - t[0] as f64, m.at[2] - t[2] as f64];
        let (s, c) = 90f64.sin_cos();
        let bent = [(d[0] * c + d[1] * s) * 0.4 + t[0] as f64 - m.at[0], (d[1] * c - d[0] * s) * 0.4 + t[2] as f64 - m.at[2]];
        let l = bent[0].hypot(bent[1]).max(1e-3);
        let to = [m.at[0] + bent[0] / l * 10.0, m.at[1], m.at[2] + bent[1] / l * 10.0];
        let on = ground_at(cx, to).is_some_and(|to| m.go_to(cx, to, 1, if leads { 0.595 } else { 0.7 }));
        if on {
            if leads {
                cx.events.push(Event::Lead { by: m.id, to: to.map(|v| v.floor() as i32) });
            }
        } else {
            let by = [m.at[0] - 8.0 + m.random.int(16) as f64, m.at[1], m.at[2] - 8.0 + m.random.int(16) as f64];
            if let Some(to) = ground_at(cx, by) {
                m.go_to(cx, to, 1, 0.7);
            }
            self.0 = m.age + 200;
        }
    }
}
/// The top of the land at a place, not far above or below.
fn ground_at(cx: &Cx, at: [f64; 3]) -> Option<[f64; 3]> {
    let [x, y, z] = at.map(|v| v.floor() as i32);
    (y - 12..y + 16).rev().find(|&y| path::kind(cx.w, x, y, z) == path::Kind::Walkable).map(|y| middle([x, y, z]))
}
/// `Raider.HoldGroundAttackGoal`: a patrol that has seen somebody stands and waits for them to come nearer.
#[derive(Clone, Debug)]
struct HoldGround;
impl Goal for HoldGround {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.is(flag::PATROLS) && m.foe.is_some() && !m.is(flag::AROUSED) && m.struck != Some(Who::Player)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.stop();
        if let Some(who) = m.foe {
            cx.events.push(Event::Call { by: m.id, who, reach: 8.0 });
        }
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(who) = m.foe {
            cx.events.push(Event::Call { by: m.id, who, reach: 8.0 });
            m.set(flag::AROUSED, true);
        }
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        if distance2(m.at, f.at) > 100.0 {
            m.look_at(f.eye, 30.0, 30.0);
            if m.random.int(50) == 0 {
                cx.events.push(m.cry(super::super::Cry::Idle));
            }
        } else {
            m.set(flag::AROUSED, true);
        }
    }
}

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
        // At its foe, or at the sheep it means to dye.
        let who = m.foe.or(m.leader.map(Who::Mob));
        if let Some(f) = who.and_then(|w| cx.foe(w)) {
            m.look_at(f.eye, 75.0, 40.0);
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Magic {
    Vexes,
    Fangs,
    Wololo,
}
/// `EvokerAttackSpellGoal`, `EvokerSummonSpellGoal` and `EvokerWololoSpellGoal`. `count[0]` is `spellCastingTickCount`.
#[derive(Clone, Debug)]
struct Spell {
    what: Magic,
    next: i32,
    warm: i32,
}
impl Spell {
    fn new(what: Magic) -> Self {
        Self { what, next: 0, warm: 0 }
    }
}
impl Goal for Spell {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.count[0] > 0 || m.age < self.next || m.foe.is_some() == (self.what == Magic::Wololo) {
            return false;
        }
        match self.what {
            Magic::Fangs => true,
            Magic::Vexes => cx.others.iter().filter(|o| o.species == Species::Vex && distance2(o.at, m.at) < 256.0).count() < m.random.int(8) as usize + 1,
            Magic::Wololo => {
                let sheep: Vec<u32> = cx.others.iter().filter(|o| o.species == Species::Sheep && o.color == 11 && distance2(o.at, m.at) < 256.0 && (o.at[1] - m.at[1]).abs() < 6.0).map(|o| o.id).collect();
                m.leader = (!sheep.is_empty()).then(|| sheep[m.random.int(sheep.len() as i32) as usize]);
                m.leader.is_some()
            }
        }
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.warm > 0 && if self.what == Magic::Wololo { m.leader.is_some() } else { m.foe.is_some() }
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let (warm, cast, every, name) = match self.what {
            Magic::Fangs => (20, 40, 100, "entity.evoker.prepare_attack"),
            Magic::Vexes => (20, 100, 340, "entity.evoker.prepare_summon"),
            Magic::Wololo => (40, 60, 140, "entity.evoker.prepare_wololo"),
        };
        (m.count[0], self.warm, self.next) = (cast, reduced(warm), m.age + every);
        m.say(name, cx.events);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if self.what == Magic::Wololo {
            m.leader = None;
        }
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.warm -= 1;
        if self.warm != 0 {
            return;
        }
        m.say("entity.evoker.cast_spell", cx.events);
        if self.what == Magic::Wololo {
            if let Some(id) = m.leader {
                cx.events.push(Event::Dye { who: id, color: 14 });
            }
            return;
        }
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        if self.what == Magic::Vexes {
            for _ in 0..3 {
                let at = [m.at[0].floor() + 0.5 + (m.random.int(5) - 2) as f64, m.at[1] + 1.0, m.at[2].floor() + 0.5 + (m.random.int(5) - 2) as f64];
                cx.events.push(Event::Birth { species: Species::Vex, at, size: 1, look: 0, baby: false, by: m.id });
            }
            return;
        }
        let a = (f.at[2] - m.at[2]).atan2(f.at[0] - m.at[0]);
        let mut fang = |far: f64, a: f64, wait: i32| cx.events.push(Event::Fangs { at: [m.at[0] + a.cos() * far, m.at[1].max(f.at[1]), m.at[2] + a.sin() * far], down: (m.at[1] - f.at[1]).abs() as i32, wait, by: m.id });
        if distance2(m.at, f.at) < 9.0 {
            (0..5).for_each(|i| fang(1.5, a + i as f64 * 0.4 * std::f64::consts::PI, 0));
            (0..8).for_each(|i| fang(2.5, a + i as f64 * 0.25 * std::f64::consts::PI + 0.4 * std::f64::consts::PI, 3));
        } else {
            (0..16).for_each(|i| fang(1.25 * (i + 1) as f64, a, i));
        }
    }
}
/// `Vex.VexCopyOwnerTargetGoal`.
#[derive(Clone, Debug)]
struct OwnersFoe;
impl Goal for OwnersFoe {
    copy!();
    fn flags(&self) -> u8 {
        0
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let foe = m.owner.and_then(|o| cx.others.iter().find(|s| s.id == o)).and_then(|o| o.foe).filter(|w| cx.foe(*w).is_some());
        m.foe = foe.or(m.foe);
        foe.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        keeps(m, cx, None, m.range as f64)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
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
                if m.foe.is_none() {
                    m.look_at(p.map(|v| v as f64 + 0.5), 180.0, 20.0);
                }
                break;
            }
        }
    }
}

// The warden, the breeze.

