//! What the player's things do: mounts, boats, carts, leads, maps, compasses, bundles, spears and the like.
#[macro_use]
mod scene;
use horizon_vita_core::art;
use horizon_vita_core::blocks::{Land, World};
use horizon_vita_core::items::{Stack, Thing};
use horizon_vita_core::mobs::{Species, flag};
use horizon_vita_core::player::Input;
use horizon_vita_core::sim::{Act, Tie, What};
use horizon_vita_core::window::{Press, Slot, Store};
use horizon_vita_core::extra;
use scene::*;

const USE: Act = Act { use_: true, use_now: true, attack: false, attack_now: false };
const HIT: Act = Act { use_: false, use_now: false, attack: true, attack_now: true };
fn ahead() -> Input {
    Input { walk: [0.0, 1.0], ..Default::default() }
}
impl Scene {
    fn go(&mut self, input: Input, ticks: usize) {
        (0..ticks).for_each(|_| self.sim.tick(&mut self.land, &input, &Act::default()));
    }
    fn act(&mut self, a: Act) {
        self.sim.tick(&mut self.land, &Input::default(), &a);
    }
    /// A thing with what is written on it.
    fn with(&self, name: &str, more: &str) -> Stack {
        Stack { more: extra::parse(self.land.blocks(), more), ..self.thing(name, 1) }
    }
    fn hand(&mut self, s: Stack) {
        self.sim.inventory.held = 0;
        self.sim.inventory.slots[0] = s;
    }
    fn mob(&mut self, s: Species, at: [f64; 3]) -> usize {
        let id = self.sim.birth(s, at, false);
        self.sim.mobs.iter().position(|m| m.id == id).unwrap()
    }
    /// Uses what is in the hand on the first mob.
    fn use_mob(&mut self) {
        let m = &self.sim.mobs[0];
        let to = [m.at[0], m.at[1] + m.height() as f64 * 0.6, m.at[2]];
        self.aim(to);
        self.act(USE);
        self.wait(5);
    }
    fn dropped(&self, name: &str) -> usize {
        self.sim.drops.iter().filter(|d| d.stack.name() == name).map(|d| d.stack.count as usize).sum()
    }
}
fn flat(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

#[test]
fn a_saddled_horse_goes_where_its_rider_looks_as_fast_as_it_can() {
    let mut s = scene!();
    let i = s.mob(Species::Horse, [0.5, 64.0, 2.5]);
    s.sim.mobs[i].set(flag::TAME, true);
    s.sim.mobs[i].pace = 0.3;
    s.hand(s.thing("saddle", 1));
    s.use_mob();
    assert!(!s.sim.mobs[0].saddle.empty() && s.sim.inventory.hand().empty());
    s.use_mob();
    assert!(s.sim.mount.is_some());
    s.sim.player.yaw = -std::f32::consts::FRAC_PI_2;
    s.go(ahead(), 40);
    let from = s.sim.player.pos;
    s.go(ahead(), 40);
    let to = s.sim.player.pos;
    // 43 blocks a second for each point of speed.
    let speed = (to[0] - from[0]) / 2.0;
    assert!((speed - 0.3 * 43.17).abs() < 0.8 && (to[2] - from[2]).abs() < 0.5, "{speed}");
    // Down again.
    s.go(Input { sneak: true, ..Default::default() }, 2);
    assert!(s.sim.mount.is_none() && s.sim.mobs[0].rider.is_none());
}
#[test]
fn a_horse_leaps_as_high_as_its_legs_allow() {
    let mut s = scene!();
    let i = s.mob(Species::Horse, [0.5, 64.0, 2.5]);
    s.sim.mobs[i].set(flag::TAME, true);
    s.sim.mobs[i].spring = 0.7;
    s.sim.mobs[i].saddle = s.thing("saddle", 1);
    s.use_mob();
    s.go(Input { jump: true, ..Default::default() }, 10);
    let mut high = 0.0f64;
    for _ in 0..30 {
        s.go(Input::default(), 1);
        high = high.max(s.sim.mobs[0].at[1] - 64.0);
    }
    // What 0.7 a tick makes against a gravity of 0.08.
    assert!((3.0..3.2).contains(&high), "{high}");
}
#[test]
fn a_wild_horse_throws_its_rider_until_it_trusts_him() {
    let mut s = scene!();
    s.mob(Species::Horse, [0.5, 64.0, 2.5]);
    let mut falls = 0;
    for _ in 0..200 {
        if s.sim.mobs[0].is(flag::TAME) {
            break;
        }
        if s.sim.mount.is_none() {
            falls += 1;
            let at = s.sim.mobs[0].at;
            s.sim.player.pos = [at[0], at[1], at[2] - 2.0];
            s.wait(1);
            s.use_mob();
        }
        s.wait(20);
    }
    assert!(s.sim.mobs[0].is(flag::TAME) && falls > 1, "{falls}");
}
#[test]
fn a_pig_goes_after_a_carrot_on_a_stick() {
    let mut s = scene!();
    let i = s.mob(Species::Pig, [0.5, 64.0, 2.5]);
    s.sim.mobs[i].saddle = s.thing("saddle", 1);
    s.use_mob();
    assert!(s.sim.mount.is_some());
    s.hand(s.thing("carrot_on_a_stick", 1));
    s.sim.player.yaw = 0.0;
    s.wait(20);
    let from = s.sim.player.pos;
    s.wait(40);
    let slow = flat(s.sim.player.pos, from) / 2.0;
    s.act(USE);
    s.wait(60);
    let from = s.sim.player.pos;
    s.wait(40);
    let fast = flat(s.sim.player.pos, from) / 2.0;
    assert!((1.8..3.2).contains(&slow) && fast > slow * 1.2 && s.sim.inventory.hand().worn == 7, "{slow} {fast}");
}
#[test]
fn a_boat_floats_and_rows_eight_blocks_a_second() {
    let mut s = scene!();
    for x in -3..4 {
        for z in 1..60 {
            s.land.set.insert([x, 63, z], s.land.blocks().exactly("water[level=0]").unwrap());
        }
    }
    s.use_on("oak_boat", [0, 63, 2], [0.5, 0.5, 0.5]);
    assert_eq!((s.sim.crafts.len(), s.sim.inventory.hand().empty()), (1, true));
    let at = s.sim.crafts[0].at;
    s.aim([at[0], at[1] + 0.3, at[2]]);
    s.act(USE);
    assert!(s.sim.craft.is_some());
    s.sim.crafts[0].yaw = 0.0;
    s.sim.player.yaw = 0.0;
    s.go(ahead(), 60);
    let from = s.sim.player.pos;
    s.go(ahead(), 20);
    let far = flat(s.sim.player.pos, from);
    // `floatBoat`: it rests where its lift is 0.65, that much of its height under the water.
    assert!((far - 8.0).abs() < 0.4 && (s.sim.crafts[0].at[1] - (63.0 + 8.0 / 9.0 - 0.65 * 0.5625)).abs() < 0.01, "{far} {:?}", s.sim.crafts[0].at);
}
#[test]
fn who_sits_in_a_boat_turns_with_it_without_a_jump() {
    let mut s = scene!();
    for x in -20..20 {
        for z in -20..20 {
            s.land.set.insert([x, 63, z], s.land.blocks().exactly("water[level=0]").unwrap());
        }
    }
    s.sim.player.pos = [0.5, 64.0, 0.5];
    s.use_on("oak_boat", [0, 63, 2], [0.5, 0.5, 0.5]);
    let at = s.sim.crafts[0].at;
    s.aim([at[0], at[1] + 0.3, at[2]]);
    s.act(USE);
    let start = s.sim.player.yaw;
    for _ in 0..30 {
        let before = s.sim.view_yaw(1.0);
        s.go(Input { walk: [1.0, 1.0], ..Default::default() }, 1);
        assert!((s.sim.view_yaw(0.0) - before).abs() < 1e-5);
    }
    assert!(s.sim.view_yaw(1.0) - start > 1.0);
}
#[test]
fn what_lies_about_joins_its_like() {
    let mut s = scene!();
    s.sim.player.pos = [20.5, 64.0, 20.5];
    for i in 0..8 {
        let at = [2.2 + (i % 3) as f64 * 0.3, 64.3, 2.2 + (i / 3) as f64 * 0.3];
        s.sim.drop(s.thing("cobblestone", 1), at);
    }
    s.sim.drop(s.thing("stick", 1), [2.5, 64.3, 2.5]);
    s.sim.drops.iter_mut().for_each(|d| d.velocity = [0.0; 3]);
    s.wait(90);
    let mut left: Vec<(&str, u8)> = s.sim.drops.iter().map(|d| (if d.stack == s.thing("stick", d.stack.count) { "stick" } else { "stone" }, d.stack.count)).collect();
    left.sort_unstable();
    assert_eq!(left, [("stick", 1), ("stone", 8)]);
    // Two that are more than a stack together stay two.
    s.sim.drops.clear();
    for n in [40, 40] {
        s.sim.drop(s.thing("cobblestone", n), [2.5, 64.3, 2.5]);
    }
    s.wait(90);
    assert_eq!(s.sim.drops.len(), 2);
}
#[test]
fn a_blast_leaves_its_loot_in_heaps() {
    let mut s = scene!();
    s.sim.player.pos = [30.5, 64.0, 30.5];
    for x in -4..5 {
        for z in -4..5 {
            s.put([x, 64, z], "leaf_litter[facing=north,segment_amount=4]");
        }
    }
    s.sim.explode(&mut s.land, [0.5, 64.5, 0.5], 4.0);
    while s.sim.drops.is_empty() {
        s.wait(1);
    }
    let litter = s.thing("leaf_litter", 1);
    let heaps: Vec<u8> = s.sim.drops.iter().filter(|d| d.stack.like(&litter)).map(|d| d.stack.count).collect();
    // `ServerExplosion.addOrAppendStack`: sixteen to a heap, and one that is not full.
    assert!(heaps.iter().map(|n| *n as i32).sum::<i32>() > 40 && heaps.iter().filter(|n| **n < 16).count() <= 1, "{heaps:?}");
}
#[test]
fn lava_takes_what_fire_can_and_a_stream_carries() {
    let mut s = scene!();
    s.sim.player.pos = [30.5, 64.0, 30.5];
    s.land.set.insert([3, 63, 3], s.land.blocks().exactly("lava[level=0]").unwrap());
    s.sim.drop(s.thing("stick", 1), [3.5, 63.6, 3.5]);
    s.sim.drop(s.thing("netherite_ingot", 1), [3.5, 63.6, 3.5]);
    s.wait(20);
    assert_eq!(s.sim.drops.iter().map(|d| d.stack).collect::<Vec<_>>(), [s.thing("netherite_ingot", 1)]);
    // Water that runs south from a spring between two walls.
    s.sim.drops.clear();
    for z in 0..7 {
        s.land.set.insert([10, 64, z], s.land.blocks().exactly(&format!("water[level={z}]")).unwrap());
        for x in [9, 11] {
            for y in [64, 65] {
                s.land.set.insert([x, y, z], s.land.blocks().exactly("stone").unwrap());
            }
        }
    }
    s.sim.drop(s.thing("stick", 1), [10.5, 64.5, 1.5]);
    s.wait(60);
    let d = &s.sim.drops[0];
    assert!(d.at[2] > 4.0 && (d.at[0] - 10.5).abs() < 0.4, "{:?}", d.at);
}
#[test]
fn a_cart_rolls_on_powered_rails_and_keeps_to_the_bend() {
    let mut s = scene!();
    for z in 2..20 {
        s.put([2, 63, z], "redstone_block");
        s.put([2, 64, z], "powered_rail[powered=true,shape=north_south,waterlogged=false]");
    }
    s.put([2, 64, 20], "rail[shape=north_east,waterlogged=false]");
    for x in 3..12 {
        s.put([x, 64, 20], "rail[shape=east_west,waterlogged=false]");
    }
    s.put([2, 64, 1], "stone");
    s.sim.player.pos = [0.5, 64.0, 2.5];
    s.hand(s.thing("minecart", 1));
    s.aim([2.5, 64.05, 2.5]);
    s.wait(1);
    s.act(USE);
    assert_eq!(s.sim.crafts.len(), 1);
    let (mut fast, mut from) = (0.0f64, s.sim.crafts[0].at);
    for _ in 0..120 {
        s.wait(1);
        let at = s.sim.crafts[0].at;
        if at[2] < 19.0 {
            fast = fast.max(at[2] - from[2]);
        }
        from = at;
    }
    assert!((fast - 0.4).abs() < 0.01 && from[0] > 6.0 && (from[2] - 20.5).abs() < 0.1, "{fast} {from:?}");
}
#[test]
fn a_lead_pulls_ties_and_snaps() {
    let mut s = scene!();
    s.mob(Species::Cow, [0.5, 64.0, 2.5]);
    s.hand(s.thing("lead", 1));
    s.use_mob();
    assert!(s.sim.mobs[0].tie == Some(Tie::Player) && s.sim.inventory.hand().empty());
    // It comes along.
    for i in 0..200 {
        s.sim.player.pos = [0.5, 64.0, 0.5 - i as f64 * 0.1];
        s.wait(1);
    }
    s.wait(20);
    let far = flat(s.sim.mobs[0].at, s.sim.player.pos);
    assert!(far < 8.0, "{far}");
    // Tied to a fence it stays near.
    let p = [0, 64, s.sim.player.pos[2] as i32 + 2];
    s.put(p, "oak_fence[east=false,north=false,south=false,waterlogged=false,west=false]");
    s.aim([p[0] as f64 + 0.5, 64.5, p[2] as f64 + 0.5]);
    s.wait(1);
    s.act(USE);
    assert!(s.sim.mobs[0].tie == Some(Tie::Post(p)) && s.sim.knots() == [p]);
    s.sim.player.pos = [30.5, 64.0, 30.5];
    s.wait(400);
    assert!(flat(s.sim.mobs[0].at, [0.5, 64.0, p[2] as f64 + 0.5]) < 7.0);
    // Without the fence it is free, and the lead lies there.
    s.put(p, "air");
    s.wait(3);
    assert!(s.sim.mobs[0].tie.is_none() && s.dropped("lead") == 1);
    // Too far away it snaps.
    s.sim.drops.clear();
    s.sim.mobs[0].tie = Some(Tie::Player);
    let at = s.sim.mobs[0].at;
    s.sim.player.pos = [at[0] + 13.0, 64.0, at[2]];
    s.wait(2);
    assert!(s.sim.mobs[0].tie.is_none() && s.dropped("lead") == 1);
}
#[test]
fn an_empty_map_fills_with_the_land_around() {
    let mut s = scene!();
    s.sim.player.pos = [10.5, 64.0, -20.5];
    for x in 0..8 {
        for z in -30..-20 {
            s.land.set.insert([x, 63, z], s.land.blocks().exactly("water[level=0]").unwrap());
        }
    }
    s.hand(s.thing("map", 1));
    s.sim.player.pitch = -1.0;
    s.act(USE);
    assert_eq!(s.sim.inventory.hand().name(), "filled_map");
    s.wait(400);
    let id = s.sim.map_of(&s.sim.inventory.hand()).unwrap();
    let m = &s.sim.maps[&id];
    assert_eq!((m.center, m.scale), ([0, 0], 0));
    let at = |x: i32, z: i32| m.colors[((z + 64) * 128 + x + 64) as usize] / 4;
    // Stone, water, and its marks: the player where he stands.
    assert!(at(20, -10) != 0 && at(4, -25) != 0 && at(20, -10) != at(4, -25));
    let me = s.sim.marks(id).into_iter().find(|k| k.kind == "player").unwrap();
    assert_eq!(me.at, [21, -40]);
}
#[test]
fn compasses_point_home_and_clocks_tell_the_time() {
    let mut s = scene!();
    s.sim.home = [0.5, 64.0, 100.5];
    let compass = s.thing("compass", 1);
    s.sim.player.pos = [0.5, 64.0, 0.5];
    // Straight ahead is the first picture's needle; behind it is half a turn on.
    s.sim.player.yaw = 0.0;
    let front = s.sim.dial(&compass, None).unwrap();
    s.sim.player.yaw = std::f32::consts::PI;
    let back = s.sim.dial(&compass, None).unwrap();
    // `items/compass.json`: the needle of picture 16 points up, that of picture 0 down.
    let shown = |s: &Scene| art::layers(&compass, "", art::State { dial: s.sim.dial(&compass, None), ..Default::default() }).first();
    let picture = |n: &str| art::named(&format!("item/compass_{n}"));
    assert_eq!((front, back, shown(&s)), (0, 16, picture("00")));
    s.sim.player.yaw = 0.0;
    assert_eq!(shown(&s), picture("16"));
    let clock = s.thing("clock", 1);
    let shows = |s: &mut Scene, t: u64| {
        s.sim.time = t as _;
        s.sim.dial(&clock, None).unwrap()
    };
    assert_eq!((shows(&mut s, 6000), shows(&mut s, 18000)), (0, 32));
    // On a lodestone it is bound to that.
    s.put([0, 64, 2], "lodestone");
    s.use_on("compass", [0, 64, 2], [0.5, 0.5, 0.0]);
    assert_eq!(s.sim.inventory.hand().more.get().target, Some([0, 64, 2]));
}
#[test]
fn a_bundle_takes_a_stack_of_all_sorts() {
    let mut s = scene!();
    s.sim.window = Some(horizon_vita_core::window::Window::new(horizon_vita_core::window::Kind::Bag));
    s.hand(s.thing("bundle", 1));
    s.sim.inventory.slots[1] = s.thing("stone", 40);
    s.sim.inventory.slots[2] = s.thing("ender_pearl", 16);
    let book = std::mem::take(&mut s.sim.book);
    let press = |s: &mut Scene, slot: usize, how: Press| {
        let mut w = s.sim.window.take().unwrap();
        w.press(Slot::Bag(slot), how, &mut s.sim.inventory, &mut s.sim.stores, &book, World::blocks(&s.land));
        s.sim.window = Some(w);
    };
    // Stone in hand put on the bundle, and pearls, which weigh four each.
    press(&mut s, 1, Press::Whole);
    press(&mut s, 0, Press::Whole);
    press(&mut s, 2, Press::Whole);
    press(&mut s, 0, Press::Whole);
    let inside = |s: &Scene| s.sim.inventory.slots[0].more.get().inside.iter().map(|i| (i.1.name().to_string(), i.1.count)).collect::<Vec<_>>();
    let all: u32 = s.sim.inventory.slots[0].more.get().inside.iter().map(|i| i.1.count as u32 * if i.1.name() == "ender_pearl" { 4 } else { 1 }).sum();
    assert_eq!(all, 64, "{:?}", inside(&s));
    // What did not fit is still in the hand.
    assert_eq!(s.sim.window.as_ref().unwrap().carried.count, 10);
}
#[test]
fn a_spear_goes_through_two_and_a_charge_takes_speed() {
    let mut s = scene!();
    for z in [3.5, 4.4] {
        let i = s.mob(Species::Cow, [0.5, 64.0, z]);
        s.sim.mobs[i].set(flag::KEEP, true);
    }
    s.hand(s.thing("iron_spear", 1));
    s.wait(30);
    s.sim.mobs[0].at = [0.5, 64.0, 3.5];
    s.sim.mobs[1].at = [0.5, 64.0, 4.4];
    s.sim.player.pos = [0.5, 64.0, 0.5];
    s.aim([0.5, 64.8, 3.5]);
    let before = [s.sim.mobs[0].health, s.sim.mobs[1].health];
    s.act(HIT);
    assert!((0..2).all(|i| (before[i] - s.sim.mobs[i].health - 3.0).abs() < 0.1), "{before:?} {} {}", s.sim.mobs[0].health, s.sim.mobs[1].health);
    // Before it has recovered it does nothing.
    let now = s.sim.mobs[0].health;
    s.wait(11);
    s.act(HIT);
    assert_eq!(s.sim.mobs[0].health, now);
}
#[test]
fn frames_hold_turn_and_give_back() {
    let mut s = scene!();
    s.put([0, 65, 3], "stone");
    s.use_on("item_frame", [0, 65, 3], [0.5, 0.5, 0.0]);
    assert_eq!(s.sim.fixtures.len(), 1);
    let what = |s: &Scene| match &s.sim.fixtures[0].what {
        What::Frame(_, i, t) => (i.name().to_string(), *t),
        _ => panic!(),
    };
    s.use_on("diamond", [0, 65, 3], [0.5, 0.5, 0.0]);
    assert_eq!(what(&s), ("diamond".into(), 0));
    s.use_on("", [0, 65, 3], [0.5, 0.5, 0.0]);
    assert_eq!(what(&s), ("diamond".into(), 1));
    s.act(HIT);
    s.wait(1);
    assert_eq!((what(&s).0.as_str(), s.dropped("diamond")), ("", 1));
    s.wait(5);
    s.act(HIT);
    assert_eq!((s.sim.fixtures.len(), s.dropped("item_frame")), (0, 1));
}
#[test]
fn a_shield_stops_a_blow_from_ahead_only() {
    let mut s = scene!();
    s.sim.wild = false;
    s.sim.inventory.off = s.thing("shield", 1);
    s.hand(Stack::default());
    s.sim.player.yaw = 0.0;
    let hold = Act { use_: true, use_now: false, attack: false, attack_now: false };
    s.act(USE);
    (0..10).for_each(|_| s.act(hold));
    assert!(s.sim.blocks_from([0.5, 64.0, 5.0]) && !s.sim.blocks_from([0.5, 64.0, -5.0]));
}
#[test]
fn a_rod_pulls_out_a_fish_when_it_bites() {
    let mut s = scene!();
    for x in -6..7 {
        for y in 60..64 {
            for z in 2..14 {
                s.land.set.insert([x, y, z], s.land.blocks().exactly("water[level=0]").unwrap());
            }
        }
    }
    s.hand(s.with("fishing_rod", "e=lure:3"));
    s.aim([0.5, 63.0, 6.0]);
    s.act(USE);
    assert!(s.sim.hook.is_some());
    let bitten = (0..1200).any(|_| {
        s.wait(1);
        s.sim.hook.as_ref().unwrap().bitten()
    });
    assert!(bitten);
    s.act(USE);
    s.wait(1);
    let got = s.sim.drops.len() + s.sim.inventory.slots.iter().skip(1).filter(|i| !i.empty()).count();
    assert!(s.sim.hook.is_none() && got > 0 && s.sim.inventory.hand().worn == 1);
}
#[test]
fn what_is_drunk_and_thrown_takes_effect() {
    use horizon_vita_core::effects as fx;
    let mut s = scene!();
    let hold = Act { use_: true, use_now: false, attack: false, attack_now: false };
    s.sim.player.pitch = -1.0;
    s.hand(s.with("potion", "p=strong_swiftness"));
    s.act(USE);
    (0..34).for_each(|_| s.act(hold));
    assert_eq!((s.sim.ills.level(fx::SPEED), s.sim.inventory.hand().name()), (2, "glass_bottle"));
    s.hand(s.thing("milk_bucket", 1));
    s.act(USE);
    (0..34).for_each(|_| s.act(hold));
    assert_eq!((s.sim.ills.level(fx::SPEED), s.sim.inventory.hand().name()), (0, "bucket"));
    // A splash weakens and poisons what stands by.
    s.mob(Species::Cow, [0.5, 64.0, 3.5]);
    s.hand(s.with("splash_potion", "p=poison"));
    s.aim([0.5, 64.2, 3.5]);
    s.act(USE);
    s.wait(20);
    assert!(s.sim.mobs[0].ills.has(fx::POISON) && s.sim.inventory.hand().empty());
}
#[test]
fn a_pearl_carries_the_one_who_throws_it() {
    let mut s = scene!();
    s.hand(s.thing("ender_pearl", 2));
    s.sim.player.pitch = -0.3;
    s.act(USE);
    for _ in 0..100 {
        s.wait(1);
        if s.sim.player.pos[2] > 8.0 {
            break;
        }
    }
    assert!(s.sim.player.pos[2] > 8.0 && s.sim.health == 15.0 && s.sim.inventory.hand().count == 1, "{:?} {}", s.sim.player.pos, s.sim.health);
}
#[test]
fn a_loyal_trident_comes_back() {
    let mut s = scene!();
    s.hand(s.with("trident", "e=loyalty:3"));
    s.sim.player.pitch = 0.1;
    let hold = Act { use_: true, use_now: false, attack: false, attack_now: false };
    s.act(USE);
    (0..12).for_each(|_| s.act(hold));
    s.act(Act::default());
    assert!(s.sim.inventory.hand().empty());
    s.wait(100);
    assert_eq!(s.sim.inventory.hand().name(), "trident");
}
#[test]
fn what_is_in_a_shulker_box_goes_along_with_it() {
    let mut s = scene!();
    s.put([0, 64, 3], "red_shulker_box[facing=up]");
    s.hold([0, 64, 3], 27, &[("diamond", 5)]);
    s.hand(s.thing("diamond_pickaxe", 1));
    s.aim([0.5, 64.5, 3.0]);
    let dig = Act { use_: false, use_now: false, attack: true, attack_now: false };
    for i in 0..60 {
        s.act(if i == 0 { HIT } else { dig });
        if s.at([0, 64, 3]) == "air" {
            break;
        }
    }
    let d = s.sim.drops.iter().find(|d| s.land.blocks().get(d.stack.item).block == "red_shulker_box").expect("the box");
    assert_eq!(d.stack.more.get().inside.iter().map(|i| i.1.count).collect::<Vec<_>>(), [5]);
    let full = d.stack;
    s.sim.drops.clear();
    s.hand(full);
    s.sim.player.pos = [0.5, 64.0, 0.5];
    s.aim([0.5, 63.99, 2.5]);
    s.wait(1);
    s.act(USE);
    let p = *s.land.set.iter().find(|b| s.land.blocks().get(*b.1).block == "red_shulker_box").unwrap().0;
    assert_eq!(s.count(p), 5);
}
#[test]
fn a_name_tag_names_and_keeps() {
    let mut s = scene!();
    s.mob(Species::Cow, [0.5, 64.0, 2.5]);
    s.hand(s.with("name_tag", "n=Mimosa"));
    s.use_mob();
    assert!(s.sim.mobs[0].name == "Mimosa" && s.sim.mobs[0].is(flag::KEEP) && s.sim.inventory.hand().empty());
}
#[test]
fn wings_carry_and_rockets_drive() {
    let mut s = scene!();
    s.sim.inventory.armor[1] = s.thing("elytra", 1);
    s.sim.player.pos = [0.5, 120.0, 0.5];
    s.sim.player.pitch = 0.1;
    s.wait(5);
    s.go(Input { jump: true, ..Default::default() }, 1);
    assert!(s.sim.player.gliding);
    s.wait(60);
    let slow = flat(s.sim.player.pos, s.sim.player.last);
    assert!(s.sim.player.pos[1] > 90.0 && slow > 0.4, "{slow} {:?}", s.sim.player.pos);
    s.hand(s.with("firework_rocket", "l=1"));
    s.sim.player.pitch = -0.1;
    s.act(USE);
    s.wait(10);
    assert!(flat(s.sim.player.pos, s.sim.player.last) > 1.4);
}
#[test]
fn a_store_of_things_is_written_on_what_holds_them() {
    // The names a stack is saved under come back as they were.
    let s = scene!();
    for (name, more) in [("filled_map", "m=3"), ("bundle", "i=0:3%2cstone%2c0%2c"), ("written_book", "n=Um%20livro;a=Max;b=Sim"), ("shield", "y=creeper:15"), ("crossbow", "e=quick_charge:2")] {
        let a = s.with(name, more);
        let b = Stack { more: extra::parse(s.land.blocks(), &extra::text(s.land.blocks(), a.more)), ..a };
        assert_eq!(a, b, "{name}");
    }
    let _ = (Store::new(false, 1), Thing::named("map"));
}
#[test]
fn a_banner_and_a_pot_keep_what_is_on_them() {
    let mut s = scene!();
    for (name, more, tool) in [("white_banner", "y=creeper:15", "wooden_axe"), ("decorated_pot", "s=angler_pottery_sherd:brick:brick:brick", "")] {
        s.sim.drops.clear();
        s.sim.player.pos = [0.5, 64.0, 0.5];
        s.hand(s.with(name, more));
        let was = s.sim.inventory.hand().more;
        s.aim([0.5, 63.99, 2.5]);
        s.wait(1);
        s.act(USE);
        s.wait(5);
        s.hand(if tool.is_empty() { Stack::default() } else { s.thing(tool, 1) });
        let p = *s.land.set.iter().find(|b| s.land.blocks().get(*b.1).block == name).unwrap_or_else(|| panic!("{name}")).0;
        s.aim([0.5, 64.4, p[2] as f64 + 0.5]);
        for i in 0..60 {
            s.act(if i == 0 { HIT } else { Act { use_: false, use_now: false, attack: true, attack_now: false } });
            if s.at(p) == "air" {
                break;
            }
        }
        assert_eq!(s.sim.drops.iter().map(|d| d.stack.more).collect::<Vec<_>>(), [was], "{name}");
    }
}
#[test]
fn what_carts_and_donkeys_hold_can_be_got_at() {
    use horizon_vita_core::window::Kind;
    let mut s = scene!();
    s.put([0, 64, 2], "rail[shape=north_south,waterlogged=false]");
    s.use_on("chest_minecart", [0, 64, 2], [0.5, 0.05, 0.5]);
    let at = s.sim.crafts[0].at;
    s.hand(Stack::default());
    s.aim([at[0], at[1] + 0.4, at[2]]);
    s.wait(1);
    s.act(USE);
    s.wait(5);
    assert!(matches!(s.sim.window.as_ref().map(|w| w.kind), Some(Kind::Shelf(..))));
    s.sim.shut();
    // The things of one that is broken lie about.
    let key = s.sim.crafts[0].key();
    s.hold(key, 27, &[("diamond", 3)]);
    for _ in 0..12 {
        s.aim([at[0], at[1] + 0.4, at[2]]);
        s.act(HIT);
        s.wait(3);
    }
    assert!(s.sim.crafts.is_empty() && s.dropped("diamond") == 3 && s.dropped("chest_minecart") == 1);
    s.sim.drops.clear();
    let i = s.mob(Species::Donkey, [0.5, 64.0, 2.5]);
    s.sim.mobs[i].set(flag::TAME, true);
    s.hand(s.thing("chest", 1));
    s.use_mob();
    assert!(s.sim.mobs[0].is(flag::CHEST));
    let m = &s.sim.mobs[0];
    let to = [m.at[0], m.at[1] + 0.9, m.at[2]];
    s.aim(to);
    s.sim.tick(&mut s.land, &Input { sneak: true, ..Default::default() }, &USE);
    s.wait(3);
    assert!(matches!(s.sim.window.as_ref().map(|w| w.kind), Some(Kind::Mount(_, 15))));
}
#[test]
fn a_cushion_is_laid_sat_on_and_taken_up() {
    let mut s = scene!();
    s.use_on("red_cushion", [0, 63, 2], [0.5, 1.0, 0.5]);
    assert_eq!((s.sim.crafts.len(), s.sim.crafts[0].name, s.sim.crafts[0].at), (1, "red_cushion", [0.5, 64.0, 2.5]));
    s.hand(Stack::default());
    s.aim([0.5, 64.2, 2.5]);
    s.wait(1);
    s.act(USE);
    s.wait(2);
    assert!(s.sim.craft.is_some() && (s.sim.player.pos[2] - 2.5).abs() < 0.01);
    s.go(Input { sneak: true, ..Default::default() }, 1);
    assert!(s.sim.craft.is_none());
    // Without the ground it does not stay.
    s.put([0, 63, 2], "air");
    s.wait(101);
    assert!(s.sim.crafts.is_empty() && s.dropped("red_cushion") == 1);
}
#[test]
fn a_touch_sets_off_a_crystal() {
    let mut s = scene!();
    s.put([0, 64, 3], "obsidian");
    s.put([2, 65, 3], "stone");
    s.sim.player.pos[2] = -1.0;
    s.hand(s.thing("end_crystal", 1));
    s.aim([0.5, 64.99, 3.5]);
    s.wait(1);
    s.act(USE);
    assert_eq!(s.sim.crafts.len(), 1);
    s.sim.player.pos = [0.5, 64.0, -12.5];
    s.hand(s.thing("snowball", 1));
    s.aim([0.5, 67.4, 3.5]);
    s.act(USE);
    s.wait(40);
    // The obsidian under it stands, and shields the ground; what is beside goes.
    assert!(s.sim.crafts.is_empty() && s.at([2, 65, 3]) == "air" && s.at([0, 64, 3]) == "obsidian");
}
#[test]
fn an_arrow_fells_a_stand_and_empties_a_frame() {
    let mut s = scene!();
    s.use_on("armor_stand", [0, 63, 2], [0.5, 1.0, 0.5]);
    assert_eq!(s.sim.fixtures.len(), 1);
    let hold = Act { use_: true, use_now: false, attack: false, attack_now: false };
    s.sim.inventory.slots[1] = s.thing("arrow", 4);
    s.hand(s.thing("bow", 1));
    s.aim([0.5, 65.0, 2.5]);
    s.act(USE);
    (0..25).for_each(|_| s.act(hold));
    s.act(Act::default());
    s.wait(5);
    assert!(s.sim.fixtures.is_empty() && s.dropped("armor_stand") == 1);
}
#[test]
fn an_ice_ball_hurts_a_little() {
    let mut s = scene!();
    s.mob(Species::Cow, [0.5, 64.0, 4.5]);
    s.hand(s.thing("ice_ball", 3));
    s.aim([0.5, 65.0, 4.5]);
    let before = s.sim.mobs[0].health;
    s.act(USE);
    s.wait(6);
    assert_eq!((before - s.sim.mobs[0].health, s.sim.inventory.hand().count), (2.0, 2));
}
#[test]
fn the_grid_makes_what_the_game_makes() {
    let s = scene!();
    let b = World::blocks(&s.land);
    let book = horizon_vita_core::recipes::Recipes::new(b);
    let make = |rows: &[&str]| {
        let grid: Vec<Stack> = rows.iter().flat_map(|r| r.split(' ')).map(|n| if n == "-" { Stack::default() } else { s.thing(n, 1) }).collect();
        book.made(&grid, 3).map(|m| (horizon_vita_core::items::name(b, m.item), m.count, extra::text(b, m.more)))
    };
    let plain = |n: &str, c: u8| Some((n.to_string(), c, String::new()));
    assert_eq!(make(&["oak_planks oak_planks oak_planks", "oak_planks - oak_planks", "oak_planks oak_planks oak_planks"]), plain("chest", 1));
    assert_eq!(make(&["oak_planks oak_planks oak_planks", "cobblestone iron_ingot cobblestone", "cobblestone redstone cobblestone"]), plain("piston", 1));
    assert_eq!(make(&["shulker_shell - -", "chest - -", "shulker_shell - -"]), plain("shulker_box", 1));
    assert_eq!(make(&["red_wool red_wool red_wool", "red_wool red_wool red_wool", "- stick -"]), plain("red_banner", 1));
    assert_eq!(make(&["bowl red_mushroom brown_mushroom", "- blue_orchid -", "- - -"]), Some(("suspicious_stew".into(), 1, "f=saturation:7:0".into())));
    assert_eq!(make(&["copper_block honeycomb -", "- - -", "- - -"]), plain("waxed_copper_block", 1));
}
#[test]
fn old_and_lived_in_places_send_armed_monsters() {
    let mut s = scene!();
    let dressed = |s: &mut Scene| {
        (0..300).filter(|_| {
            s.sim.mobs.clear();
            let id = s.sim.appear(&s.land, Species::Zombie, [4.5, 64.0, 4.5], false, None);
            s.sim.mobs.iter().any(|m| m.id == id && m.wears.iter().any(|w| !w.empty()))
        }).count()
    };
    // A new world spares whoever begins in it.
    assert_eq!((s.sim.hardship([0.0; 3]), dressed(&mut s)), (0.0, 0));
    // On the day of a new moon.
    (s.sim.days, s.sim.time) = (76, 18000);
    for _ in 0..3 {
        s.wait(20);
    }
    let new = s.sim.hardship([0.0; 3]);
    let saved = s.sim.save(World::blocks(&s.land));
    assert!((0.0..0.1).contains(&new) && saved.contains("lived 0 0 "), "{new}");
    // Fifty hours about the same place: `(0.75 + 0.25 + 0.75) * 2` is 3.5, which is three quarters of the way.
    let saved: String = saved.lines().map(|l| if l.starts_with("lived ") { l.rsplit_once(' ').unwrap().0.to_string() + " 3600000\n" } else { l.to_string() + "\n" }).collect();
    s.sim.load(World::blocks(&s.land), &saved).expect("a saved game");
    let old = s.sim.hardship([0.0; 3]);
    let n = dressed(&mut s);
    // 0.15 of that many wear something.
    assert!((0.74..0.9).contains(&old) && (18..55).contains(&n), "{old} {n}");
}

/// Three blocks deep, on the floor of the scene.
fn heap(s: &mut Scene) {
    let snow = s.land.blocks().state("powder_snow").unwrap();
    for (x, z) in (-2..=2).flat_map(|x| (-2..=2).map(move |z| (x, z))) {
        (64..67).for_each(|y| _ = s.land.set(x, y, z, snow));
    }
}
#[test]
fn powder_snow_swallows_freezes_and_breaks_a_fall() {
    let mut s = scene!();
    heap(&mut s);
    s.sim.survival = true;
    s.sim.player.pos = [0.5, 90.0, 0.5];
    s.wait(80);
    // From 23 blocks up nothing is broken, and one sinks to the ground.
    assert!((s.sim.player.pos[1] - 64.0).abs() < 1e-3 && s.sim.health == 20.0, "{:?} {}", s.sim.player.pos, s.sim.health);
    // Seven seconds until one is frozen, and half a heart every two seconds after that.
    let before = s.sim.frozen;
    assert!(before > 0 && before < 140);
    s.wait((140 - before) as usize);
    assert_eq!((s.sim.frozen, s.sim.health), (140, 20.0));
    s.sim.needs.food = 10;
    s.wait(80);
    assert_eq!(s.sim.health, 18.0);
    // Frozen one walks at half the speed.
    assert!((s.sim.player.traits.speed - 0.5).abs() < 1e-3);
    // Leather on any part keeps one warm.
    s.sim.inventory.armor[2] = s.thing("leather_leggings", 1);
    s.wait(80);
    assert_eq!((s.sim.frozen, s.sim.health), (0, 18.0));
}
#[test]
fn leather_boots_walk_on_powder_snow() {
    let mut s = scene!();
    heap(&mut s);
    s.sim.inventory.armor[3] = s.thing("leather_boots", 1);
    s.sim.player.pos = [0.5, 67.5, 0.5];
    s.wait(30);
    assert!((s.sim.player.pos[1] - 67.0).abs() < 1e-3, "{:?}", s.sim.player.pos);
    // Sneaking one goes down, and jumping up again.
    s.go(Input { sneak: true, ..Default::default() }, 40);
    let low = s.sim.player.pos[1];
    assert!(low < 66.0, "{low}");
    s.go(Input { jump: true, ..Default::default() }, 60);
    assert!(s.sim.player.pos[1] > 66.9, "{:?}", s.sim.player.pos);
    // Iron ones do not carry.
    s.sim.inventory.armor[3] = s.thing("iron_boots", 1);
    s.wait(60);
    assert!((s.sim.player.pos[1] - 64.0).abs() < 1e-3, "{:?}", s.sim.player.pos);
}
#[test]
fn every_potion_can_be_drunk_in_creative_too() {
    for survival in [true, false] {
        let mut s = scene!();
        s.sim.survival = survival;
        for p in horizon_vita_core::wares::potions().iter().filter(|p| !p.effects.is_empty()) {
            s.sim.ills.clear();
            (s.sim.health, s.sim.spare) = (20.0, 0.0);
            s.hand(s.with("potion", &format!("p={}", p.id)));
            for _ in 0..33 {
                s.act(Act { use_: true, use_now: s.sim.eating == 0, ..Act::default() });
            }
            for e in p.effects {
                let kind = horizon_vita_core::wares::effect(e.0).unwrap();
                if horizon_vita_core::wares::effects()[kind as usize].instant {
                    continue;
                }
                let left = s.sim.ills.left(kind);
                assert!(s.sim.ills.level(kind) as i32 == e.2 as i32 + 1 && (e.1 - 40..=e.1).contains(&left), "{} {}: {left} of {}", p.id, e.0, e.1);
            }
            if p.id == "harming" {
                assert_eq!(s.sim.health, if survival { 14.0 } else { 20.0 });
            }
        }
    }
}
#[test]
fn some_potions_do_their_work_when_one_dies() {
    use horizon_vita_core::effects::{self as fx, Effect};
    let mut s = scene!();
    let dies = |s: &mut Scene, kind: u8| {
        s.sim.mobs.clear();
        let i = s.mob(Species::Zombie, [3.5, 64.0, 3.5]);
        let m = &mut s.sim.mobs[i];
        m.affect(Effect::new(kind, 2000, 0), 1.0, &mut Vec::new());
        assert!(m.ills.has(kind));
        m.health = 0.0;
        s.wait(25);
    };
    dies(&mut s, fx::OOZING);
    let slimes: Vec<i32> = s.sim.mobs.iter().filter(|m| m.species == Species::Slime).map(|m| m.size).collect();
    assert_eq!(slimes, [2, 2]);
    dies(&mut s, fx::WEAVING);
    let web = s.land.blocks().state("cobweb").unwrap();
    let webs = (2..5).flat_map(|x| (2..5).flat_map(move |z| (63..66).map(move |y| (x, y, z)))).filter(|p| s.land.block(p.0, p.1, p.2) == Some(web)).count();
    assert!((1..=3).contains(&webs), "{webs}");
    // The wind throws whoever stands by.
    s.sim.player.pos = [4.5, 64.0, 3.5];
    dies(&mut s, fx::WIND);
    assert!(s.sim.player.pos[0] > 5.0, "{:?}", s.sim.player.pos);
}
#[test]
fn potions_help_mobs_as_they_help_the_player() {
    use horizon_vita_core::effects::{self as fx, Effect};
    let mut s = scene!();
    let i = s.mob(Species::Cow, [3.5, 64.0, 3.5]);
    let m = &mut s.sim.mobs[i];
    let mut none = Vec::new();
    m.affect(Effect::new(fx::RESISTANCE, 2000, 1), 1.0, &mut none);
    let before = m.health;
    m.damage(5.0, None, None, &mut none);
    assert_eq!(before - m.health, 3.0);
    m.affect(Effect::new(fx::FIREPROOF, 2000, 0), 1.0, &mut none);
    m.fire = 200;
    let before = m.health;
    s.wait(60);
    assert_eq!((s.sim.mobs[i].health, s.sim.mobs[i].fire), (before, 0));
}
