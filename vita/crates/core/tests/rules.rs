//! What the game's own rules make of this client's world. They need the files made from the player's own game, which
//! are no part of this project: `HORIZON_VITA_GAME` is the folder with `world.hvw`, `game.hvp` and `land`.
use horizon_vita_core::blocks::{Blocks, Land, World};
use horizon_vita_core::items::{Stack, Thing, by_name};
use horizon_vita_core::mobs::Species;
use horizon_vita_core::window::Store;
use horizon_vita_core::player::Input;
use horizon_vita_core::rules::Rules;
use horizon_vita_core::sim::{Act, Sim};
use horizon_vita_core::{format, pack};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

struct Game {
    blocks: Arc<Blocks>,
    rules: Arc<Rules>,
}
fn game() -> Option<&'static Game> {
    static GAME: OnceLock<Option<Game>> = OnceLock::new();
    GAME.get_or_init(|| {
        let folder = std::path::PathBuf::from(std::env::var("HORIZON_VITA_GAME").ok()?);
        pack::use_pack(pack::Pack::decode(&std::fs::read(folder.join("game.hvp")).unwrap()).unwrap());
        let h = format::read_header(&mut std::io::BufReader::new(std::fs::File::open(folder.join("world.hvw")).unwrap())).unwrap();
        Some(Game { blocks: Arc::new(Blocks::new(&h.states)), rules: Arc::new(Rules::read(&folder.join("land")).unwrap()) })
    })
    .as_ref()
}

/// Stone up to y 63 and nothing above, but for what is put there.
struct Field {
    game: &'static Game,
    set: HashMap<[i32; 3], u16>,
}
impl World for Field {
    fn block(&self, x: i32, y: i32, z: i32) -> Option<u16> {
        (x.abs() < 100 && z.abs() < 100).then(|| self.set.get(&[x, y, z]).copied().unwrap_or(if y < 64 { self.game.blocks.item("stone").unwrap() } else { 0 }))
    }
    fn light(&self, _: i32, y: i32, _: i32) -> (u8, u8) {
        (if y < 64 { 0 } else { 15 }, 0)
    }
    fn blocks(&self) -> &Blocks {
        &self.game.blocks
    }
    fn heights(&self) -> (i32, i32) {
        (0, 128)
    }
}
impl Land for Field {
    fn set(&mut self, x: i32, y: i32, z: i32, id: u16) -> bool {
        self.block(x, y, z) != Some(id) && {
            self.set.insert([x, y, z], id);
            true
        }
    }
    fn world(&self) -> &dyn World {
        self
    }
}
/// A player with a pick in the hand, on the stone at the origin, facing +z.
struct Scene {
    sim: Sim,
    land: Field,
}
impl Scene {
    fn new() -> Option<Self> {
        let game = game()?;
        let mut sim = Sim::new([0.5, 64.0, 0.5], 0.0);
        (sim.survival, sim.wild, sim.rules) = (true, false, Some(game.rules.clone()));
        let mut s = Self { sim, land: Field { game, set: HashMap::new() } };
        s.wait(6);
        Some(s)
    }
    fn wait(&mut self, ticks: usize) {
        (0..ticks).for_each(|_| self.sim.tick(&mut self.land, &Input::default(), &Act::default()));
    }
    fn put(&mut self, p: [i32; 3], name: &str) {
        let id = self.land.blocks().exactly(name).unwrap_or_else(|| panic!("{name}"));
        self.sim.change(&mut self.land, p, id);
    }
    fn at(&self, p: [i32; 3]) -> String {
        self.land.name(self.land.block(p[0], p[1], p[2]).unwrap())
    }
    /// Uses `item` on a face of a block, looking there from two blocks away.
    fn use_on(&mut self, item: &str, p: [i32; 3], look: [f64; 3]) {
        self.sim.inventory.slots[0] = if item.is_empty() { Stack::default() } else { Stack::new(by_name(self.land.blocks(), item).unwrap_or_else(|| panic!("{item}")), 1) };
        self.sim.inventory.held = 0;
        // Water may have carried the player off.
        (self.sim.player.pos, self.sim.player.velocity) = ([0.5, 64.0, 0.5], [0.0; 3]);
        self.aim(std::array::from_fn(|i| p[i] as f64 + look[i]));
        self.wait(1);
        self.sim.tick(&mut self.land, &Input::default(), &Act { use_: true, use_now: true, ..Default::default() });
        self.wait(1);
    }
    fn aim(&mut self, to: [f64; 3]) {
        let eye = self.sim.eye();
        let d: [f64; 3] = std::array::from_fn(|i| to[i] - eye[i]);
        self.sim.player.yaw = (-d[0]).atan2(d[2]) as f32;
        self.sim.player.pitch = (-d[1]).atan2((d[0] * d[0] + d[2] * d[2]).sqrt()) as f32;
    }
}
macro_rules! scene {
    () => {
        match Scene::new() {
            Some(s) => s,
            None => return,
        }
    };
}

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

impl Scene {
    fn thing(&self, name: &str, count: u8) -> Stack {
        Stack::new(by_name(self.land.blocks(), name).unwrap(), count)
    }
    fn hold(&mut self, p: [i32; 3], places: usize, what: &[(&str, u8)]) {
        let mut store = Store::new(false, places);
        for (i, w) in what.iter().enumerate() {
            store.items[i] = self.thing(w.0, w.1);
        }
        self.sim.stores.insert(p, store);
    }
    fn count(&self, p: [i32; 3]) -> i32 {
        self.sim.stores.get(&p).map_or(0, |s| s.items.iter().map(|i| i.count as i32).sum())
    }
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
    s.sim.drop(stone, [0.5, 66.2, 4.5]);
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
