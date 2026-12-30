//! What the game's own rules make of this client's world.
#[macro_use]
mod scene;
use horizon_vita_core::blocks::{Land, World};
use horizon_vita_core::items::{Stack, Thing, by_name};
use horizon_vita_core::mobs::Species;
use horizon_vita_core::player::Input;
use horizon_vita_core::sim::Act;
use std::collections::HashMap;
use scene::*;

#[test]
fn water_fills_a_stair_and_stays_when_it_goes() {
    let mut s = scene!();
    s.put([0, 64, 3], "oak_stairs[facing=south,half=bottom,shape=straight,waterlogged=false]");
    s.use_on("water_bucket", [0, 64, 3], [0.5, 0.3, 0.0]);
    assert!(s.at([0, 64, 3]).contains("waterlogged=true"), "{}", s.at([0, 64, 3]));
    assert_eq!(s.sim.inventory.hand().name(), "bucket");
    // It runs out over the floor, but not through the stair's back.
    s.wait(60);
    assert!(s.at([0, 64, 2]).starts_with("water"), "{}", s.at([0, 64, 2]));
    s.use_on("bucket", [0, 64, 3], [0.5, 0.7, 0.4]);
    assert!(s.at([0, 64, 3]).contains("waterlogged=false"));
    s.wait(120);
    assert_eq!(s.at([0, 64, 2]), "air");
}
#[test]
fn a_lever_lights_a_lamp_through_dust() {
    let mut s = scene!();
    s.put([0, 64, 3], "redstone_lamp[lit=false]");
    s.use_on("redstone", [0, 63, 2], [0.5, 1.0, 0.5]);
    assert!(s.at([0, 64, 2]).starts_with("redstone_wire"), "{}", s.at([0, 64, 2]));
    // The dust runs from the lever on through to the lamp.
    s.use_on("lever", [0, 63, 1], [0.5, 1.0, 0.5]);
    s.use_on("", [0, 64, 1], [0.5, 0.2, 0.5]);
    assert!(s.at([0, 64, 1]).contains("powered=true"), "{}", s.at([0, 64, 1]));
    assert_eq!(s.at([0, 64, 3]), "redstone_lamp[lit=true]");
    s.use_on("", [0, 64, 1], [0.5, 0.2, 0.5]);
    s.wait(10);
    assert_eq!(s.at([0, 64, 3]), "redstone_lamp[lit=false]");
}
/// Puts a block, waits, and says what became of some places.
fn after(blocks: &[([i32; 3], &str)], ticks: usize, look: &[[i32; 3]]) -> Option<Vec<String>> {
    let mut s = Scene::new()?;
    blocks.iter().for_each(|(p, n)| s.put(*p, n));
    s.wait(ticks);
    Some(look.iter().map(|p| s.at(*p)).collect())
}
#[test]
fn things_fall_with_what_held_them() {
    let mut s = scene!();
    for (p, n) in [([5, 64, 5], "stone"), ([5, 65, 5], "torch"), ([5, 64, 6], "vine[south=false,north=true,east=false,west=false,up=false]"), ([6, 64, 5], "ladder[facing=east]"), ([4, 64, 5], "wall_torch[facing=west]"), ([5, 65, 7], "oak_leaves[distance=1,persistent=true]")] {
        s.put(p, n);
    }
    s.wait(5);
    assert!(s.at([5, 64, 6]).starts_with("vine") && s.at([6, 64, 5]).starts_with("ladder"));
    s.sim.shatter(&mut s.land, [5, 64, 5], true);
    s.wait(5);
    assert_eq!([[5, 64, 5], [5, 65, 5], [5, 64, 6], [6, 64, 5], [4, 64, 5]].map(|p| s.at(p)), ["air"; 5]);
    let names: Vec<_> = s.sim.drops.iter().map(|d| d.stack.name().to_string()).collect();
    assert!(s.sim.drops.len() >= 3, "{names:?}");
}
#[test]
fn water_washes_snow_away_and_a_shovel_makes_snowballs_of_it() {
    let mut s = scene!();
    (1..4).for_each(|x| s.put([x, 64, 4], "snow[layers=1]"));
    let snow = s.land.block(3, 64, 4).unwrap();
    s.put([0, 64, 4], "water[level=0]");
    s.wait(40);
    assert!(s.at([2, 64, 4]).starts_with("water"), "{}", s.at([2, 64, 4]));
    assert!(s.sim.drops.is_empty(), "{:?}", s.sim.drops);
    assert_eq!(dig(&mut s, snow, "iron_shovel").0, [("snowball".to_string(), 1)]);
}
#[test]
fn a_piston_pushes_and_a_sticky_one_pulls_back() {
    let mut s = scene!();
    s.put([4, 64, 4], "sticky_piston[facing=east,extended=false]");
    s.put([5, 64, 4], "gold_block");
    s.put([4, 64, 3], "redstone_block");
    s.wait(8);
    assert_eq!((s.at([6, 64, 4]).as_str(), s.at([5, 64, 4]).as_str()), ("gold_block", "piston_head[facing=east,short=false,type=sticky]"));
    s.put([4, 64, 3], "air");
    s.wait(8);
    assert_eq!((s.at([5, 64, 4]).as_str(), s.at([6, 64, 4]).as_str()), ("gold_block", "air"));
}
#[test]
fn sand_falls_and_concrete_sets_in_water() {
    let Some(all) = after(&[([4, 70, 4], "sand"), ([8, 64, 4], "water[level=0]"), ([8, 70, 4], "red_concrete_powder")], 60, &[[4, 64, 4], [4, 70, 4], [8, 64, 4]]) else { return };
    assert_eq!(all, ["sand", "air", "red_concrete"]);
}
#[test]
fn a_plate_feels_who_stands_on_it_and_lets_go() {
    let mut s = scene!();
    s.put([0, 64, 0], "stone_pressure_plate[powered=false]");
    s.wait(3);
    assert_eq!(s.at([0, 64, 0]), "stone_pressure_plate[powered=true]");
    s.sim.player.pos = [6.5, 64.0, 6.5];
    s.wait(30);
    assert_eq!(s.at([0, 64, 0]), "stone_pressure_plate[powered=false]");
}

#[test]
fn a_dispenser_empties_a_bucket_and_shoots_arrows() {
    let mut s = scene!();
    s.put([0, 64, 5], "dispenser[facing=north,triggered=false]");
    s.hold([0, 64, 5], 9, &[("water_bucket", 1)]);
    let press = |s: &mut Scene| {
        for block in ["redstone_block", "air"] {
            s.put([1, 64, 5], block);
            s.wait(6);
        }
    };
    press(&mut s);
    assert!(s.at([0, 64, 4]).starts_with("water"), "{}", s.at([0, 64, 4]));
    assert_eq!(s.sim.stores[&[0, 64, 5]].items[0].name(), "bucket");
    // The bucket takes the water up again.
    press(&mut s);
    s.wait(150);
    assert_eq!((s.at([0, 64, 4]).as_str(), s.sim.stores[&[0, 64, 5]].items[0].name()), ("air", "water_bucket"));
    s.hold([0, 64, 5], 9, &[("arrow", 5)]);
    s.sim.player.pos = [4.5, 64.0, 0.5];
    press(&mut s);
    assert_eq!((s.sim.arrows.len(), s.count([0, 64, 5])), (1, 4));
}
#[test]
fn a_hopper_moves_things_on_and_a_comparator_tells() {
    let mut s = scene!();
    s.put([0, 66, 4], "chest[facing=north,type=single,waterlogged=false]");
    s.put([0, 65, 4], "hopper[enabled=true,facing=down]");
    s.put([0, 64, 4], "barrel[facing=up,open=false]");
    s.put([1, 64, 4], "comparator[facing=west,mode=compare,powered=false]");
    s.put([2, 64, 4], "redstone_wire[east=side,north=none,power=0,south=none,west=side]");
    s.hold([0, 66, 4], 27, &[("stone", 3)]);
    s.wait(8 * 5 + 10);
    assert_eq!([s.count([0, 66, 4]), s.count([0, 65, 4]), s.count([0, 64, 4])], [0, 0, 3]);
    assert!(s.at([2, 64, 4]).contains("power=1"), "{}", s.at([2, 64, 4]));
    // What lies on it goes in, and a powered one rests.
    let stone = s.thing("stone", 2);
    s.put([0, 66, 4], "air");
    s.put([-1, 65, 4], "redstone_block");
    s.sim.drop_at(stone, [0.5, 66.2, 4.5], [0.0; 3], 10);
    s.wait(30);
    assert_eq!(s.count([0, 64, 4]), 3);
    s.put([-1, 65, 4], "air");
    s.wait(50);
    assert_eq!(s.count([0, 64, 4]), 5);
}
#[test]
fn iron_and_a_pumpkin_make_a_golem() {
    let mut s = scene!();
    for p in [[0, 64, 4], [0, 65, 4], [1, 65, 4], [-1, 65, 4]] {
        s.put(p, "iron_block");
    }
    s.put([0, 66, 4], "carved_pumpkin[facing=north]");
    s.wait(2);
    assert_eq!((s.sim.mobs.len(), s.sim.mobs[0].species, s.at([0, 65, 4]).as_str()), (1, Species::IronGolem, "air"));
}
#[test]
fn an_axolotl_goes_into_a_bucket_and_comes_out_the_same() {
    let mut s = scene!();
    s.sim.birth(Species::Axolotl, [0.5, 64.0, 2.5], false);
    s.sim.mobs[0].look = 3;
    let at = s.sim.mobs[0].at;
    s.sim.inventory.slots[0] = s.thing("water_bucket", 1);
    s.aim([at[0], at[1] + 0.2, at[2]]);
    s.sim.tick(&mut s.land, &Input::default(), &Act { use_: true, use_now: true, ..Default::default() });
    assert_eq!((s.sim.inventory.hand().name(), Thing::named("axolotl_bucket").is_some()), ("axolotl_bucket", true));
    s.wait(3);
    assert!(s.sim.mobs.is_empty());
    let full = s.sim.inventory.hand();
    s.aim([0.5, 64.0, 2.5]);
    s.wait(1);
    s.sim.inventory.slots[0] = full;
    s.sim.tick(&mut s.land, &Input::default(), &Act { use_: true, use_now: true, ..Default::default() });
    assert_eq!((s.sim.mobs.len(), s.sim.mobs[0].look, s.sim.inventory.hand().name()), (1, 3, "bucket"));
}

#[test]
fn fire_catches_on_the_side_of_wood_but_not_of_stone() {
    let mut s = scene!();
    s.put([0, 65, 3], "stone");
    s.use_on("flint_and_steel", [0, 65, 3], [0.5, 0.5, 0.0]);
    assert_eq!(s.at([0, 65, 2]), "air");
    s.put([0, 65, 3], "oak_log[axis=y]");
    s.use_on("flint_and_steel", [0, 65, 3], [0.5, 0.5, 0.0]);
    assert!(s.at([0, 65, 2]).starts_with("fire") && s.at([0, 65, 2]).contains("south=true"), "{}", s.at([0, 65, 2]));
    s.put([2, 64, 3], "oak_planks");
    s.use_on("flint_and_steel", [2, 64, 3], [0.5, 1.0, 0.5]);
    assert!(s.at([2, 65, 3]).starts_with("fire"), "{}", s.at([2, 65, 3]));
}
#[test]
fn a_new_life_leaves_the_land_going() {
    let mut s = scene!();
    s.put([0, 65, 4], "hopper[enabled=true,facing=down]");
    s.put([0, 64, 4], "barrel[facing=up,open=false]");
    s.hold([0, 65, 4], 5, &[("stone", 2)]);
    s.wait(100);
    s.put([0, 64, -6], "water[level=0]");
    s.sim.start_over([0.5, 64.0, 0.5]);
    s.sim.wild = false;
    s.wait(60);
    assert!(s.at([3, 64, -6]).starts_with("water"), "{}", s.at([3, 64, -6]));
    // What they hold came along, and is passed on as before.
    let more = s.thing("stone", 1);
    s.sim.drop(more, [0.5, 66.0, 4.5]);
    s.wait(60);
    assert_eq!([s.count([0, 65, 4]), s.count([0, 64, 4])], [0, 3]);
}
/// Digs out a block with a tool in a survival world and tells what was left of it: things with their number, and
/// experience.
fn dig(s: &mut Scene, id: u16, tool: &str) -> (Vec<(String, i32)>, i32) {
    let at = [0, 64, 2];
    s.sim.drops.clear();
    s.sim.orbs.clear();
    s.sim.inventory = Default::default();
    s.land.set.clear();
    s.land.set(at[0], at[1], at[2], id);
    if !tool.is_empty() {
        s.sim.inventory.slots[0] = Stack::new(by_name(s.land.blocks(), tool).unwrap(), 1);
    }
    (s.sim.player.pos, s.sim.player.velocity) = ([0.5, 64.0, -0.4], [0.0; 3]);
    let i = s.land.blocks().get(id);
    let to = i.boxes.first().or(i.reach.first()).map_or([0.5; 3], |b| std::array::from_fn(|k| (b[k] + b[k + 3]) as f64 / 2.0));
    s.aim(std::array::from_fn(|i| at[i] as f64 + to[i]));
    let mut seen: HashMap<String, i32> = HashMap::new();
    for n in 0..1200 {
        // Redstone ore lights up at the first touch, so its name tells.
        if s.land.block(at[0], at[1], at[2]).is_none_or(|b| s.land.blocks().get(b).block != s.land.blocks().get(id).block) {
            break;
        }
        s.sim.tick(&mut s.land, &Input::default(), &Act { attack: true, attack_now: n == 0, ..Default::default() });
    }
    for d in &s.sim.drops {
        *seen.entry(horizon_vita_core::items::name(s.land.blocks(), d.stack.item)).or_default() += d.stack.count as i32;
    }
    let mut all: Vec<_> = seen.into_iter().collect();
    all.sort();
    (all, s.sim.orbs.iter().map(|o| o.worth).sum())
}
#[test]
fn every_ore_leaves_what_it_should_for_the_right_tool_only() {
    let mut s = scene!();
    // The ore, what comes of it, how many, the experience, and the least pickaxe that gets it.
    let ores = [
        ("coal_ore", "coal", 1..=1, 0..=2, 0),
        ("iron_ore", "raw_iron", 1..=1, 0..=0, 1),
        ("copper_ore", "raw_copper", 2..=5, 0..=0, 1),
        ("gold_ore", "raw_gold", 1..=1, 0..=0, 2),
        ("redstone_ore", "redstone", 4..=5, 1..=5, 2),
        ("lapis_ore", "lapis_lazuli", 4..=9, 2..=5, 1),
        ("diamond_ore", "diamond", 1..=1, 3..=7, 2),
        ("emerald_ore", "emerald", 1..=1, 3..=7, 2),
        ("nether_quartz_ore", "quartz", 1..=1, 2..=5, 0),
        ("nether_gold_ore", "gold_nugget", 2..=6, 0..=1, 0),
        ("ancient_debris", "ancient_debris", 1..=1, 0..=0, 3),
    ];
    let picks = ["wooden_pickaxe", "stone_pickaxe", "iron_pickaxe", "diamond_pickaxe"];
    for (ore, thing, many, worth, least) in ores {
        for ore in [ore.to_string(), format!("deepslate_{ore}")] {
            let Some(id) = s.land.blocks().item(&ore) else { continue };
            for _ in 0..6 {
                let (left, points) = dig(&mut s, id, picks[least]);
                assert!(left.len() == 1 && left[0].0 == thing && many.contains(&left[0].1), "{ore}: {left:?}");
                assert!(worth.contains(&points), "{ore}: {points} points");
            }
            if least > 0 {
                assert_eq!(dig(&mut s, id, picks[least - 1]), (vec![], 0), "{ore} with too soft a pickaxe");
            }
        }
    }
}
#[test]
fn whatever_can_be_dug_leaves_something_but_what_the_game_leaves_empty() {
    let mut s = scene!();
    let names: Vec<(u16, String)> = s.land.blocks().items.iter().map(|&i| (i, s.land.blocks().get(i).block.to_string())).collect();
    let mut none = Vec::new();
    for (id, name) in names {
        let i = s.land.blocks().get(id);
        if i.hardness < 0.0 || i.fluid && !i.wet {
            continue;
        }
        let tool = ["", "diamond_pickaxe", "diamond_axe", "diamond_shovel", "diamond_hoe", "diamond_sword", "shears"].into_iter().find(|t| {
            let t = by_name(s.land.blocks(), t).and_then(Thing::of);
            t.is_some_and(|t| t.item().tool == i.tool)
        });
        // What takes its chance has a few.
        if (0..4).all(|_| dig(&mut s, id, tool.unwrap_or("")).0.is_empty()) {
            none.push(name);
        }
    }
    // What only shears or silk touch take whole, what breaks for good, and what comes with luck.
    let empty = ["leaves", "glass", "glass_pane", "ice", "coral", "coral_fan", "_bed", "grass", "fern", "bush", "sprouts", "vine", "amethyst_bud", "budding_amethyst", "sculk_sensor", "spawner", "mushroom_block", "mushroom_stem"];
    let others = ["cobweb", "cake", "dragon_egg", "light", "sculk", "sculk_vein", "sculk_catalyst", "sculk_shrieker", "reinforced_deepslate", "suspicious_sand", "suspicious_gravel", "chiseled_bookshelf", "glow_lichen", "structure_void", "turtle_egg", "bee_nest", "small_dripleaf", "hanging_roots", "frogspawn", "vault", "pale_hanging_moss"];
    // These hang by themselves, or have no side they cling to.
    let loose = ["mangrove_propagule", "resin_clump"];
    let barred = |n: &str| empty.iter().any(|e| n.ends_with(e)) || n.starts_with("infested_") || others.contains(&n) || loose.contains(&n);
    none.retain(|n| !barred(n));
    assert_eq!(none, Vec::<String>::new());
}
#[test]
fn a_whole_bed_leaves_one_bed_from_either_half() {
    let mut s = scene!();
    for (z, look) in [(2, "foot"), (3, "head")] {
        s.land.set.clear();
        s.put([0, 64, 2], "red_bed[facing=south,occupied=false,part=foot]");
        s.put([0, 64, 3], "red_bed[facing=south,occupied=false,part=head]");
        s.sim.drops.clear();
        s.sim.inventory = Default::default();
        s.sim.player.pos = [0.5, 64.0, 0.5];
        s.aim([0.5, 64.4, z as f64 + 0.5]);
        for n in 0..60 {
            s.sim.tick(&mut s.land, &Input::default(), &Act { attack: n < 40, attack_now: n == 0, ..Default::default() });
        }
        let left: Vec<_> = s.sim.drops.iter().map(|d| (horizon_vita_core::items::name(s.land.blocks(), d.stack.item), d.stack.count)).collect();
        assert_eq!(left, [("red_bed".to_string(), 1)], "from the {look}");
        assert_eq!((s.at([0, 64, 2]).as_str(), s.at([0, 64, 3]).as_str()), ("air", "air"));
    }
}
#[test]
fn blocks_are_as_hard_as_the_game_has_them() {
    let s = scene!();
    let b = s.land.blocks();
    let hard = |n: &str| b.get(b.item(n).unwrap()).hardness;
    let known = [("decorated_pot", 0.0), ("red_shulker_box", 2.0), ("white_banner", 1.0), ("waxed_copper_block", 3.0), ("candle", 0.1), ("piston", 1.5), ("cauldron", 2.0), ("skeleton_skull", 1.0), ("ender_chest", 22.5), ("obsidian", 50.0), ("oak_sign", 1.0), ("heavy_core", 10.0), ("conduit", 3.0)];
    known.iter().for_each(|(n, h)| assert_eq!(hard(n), *h, "{n}"));
}
