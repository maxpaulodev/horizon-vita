//! A stone field with the game's own rules, and a player on it. It needs the files made from the player's own game,
//! which are no part of this project: `HORIZON_VITA_GAME` is the folder with `world.hvw`, `game.hvp` and `land`.
#![allow(dead_code, reason = "each test file uses a part of it")]
use horizon_vita_core::blocks::{Blocks, Land, World};
use horizon_vita_core::items::{Stack, by_name};
use horizon_vita_core::window::Store;
use horizon_vita_core::player::Input;
use horizon_vita_core::rules::Rules;
use horizon_vita_core::sim::{Act, Sim};
use horizon_vita_core::{format, pack};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub struct Game {
    pub blocks: Arc<Blocks>,
    pub rules: Arc<Rules>,
}
pub fn game() -> Option<&'static Game> {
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
pub struct Field {
    pub game: &'static Game,
    pub set: HashMap<[i32; 3], u16>,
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
pub struct Scene {
    pub sim: Sim,
    pub land: Field,
}
impl Scene {
    pub fn new() -> Option<Self> {
        let game = game()?;
        let mut sim = Sim::new([0.5, 64.0, 0.5], 0.0);
        (sim.survival, sim.wild, sim.rules) = (true, false, Some(game.rules.clone()));
        let mut s = Self { sim, land: Field { game, set: HashMap::new() } };
        s.wait(6);
        Some(s)
    }
    pub fn wait(&mut self, ticks: usize) {
        (0..ticks).for_each(|_| self.sim.tick(&mut self.land, &Input::default(), &Act::default()));
    }
    pub fn put(&mut self, p: [i32; 3], name: &str) {
        let id = self.land.blocks().exactly(name).unwrap_or_else(|| panic!("{name}"));
        self.sim.change(&mut self.land, p, id);
    }
    pub fn at(&self, p: [i32; 3]) -> String {
        self.land.name(self.land.block(p[0], p[1], p[2]).unwrap())
    }
    /// Uses `item` on a face of a block, looking there from two blocks away.
    pub fn use_on(&mut self, item: &str, p: [i32; 3], look: [f64; 3]) {
        self.sim.inventory.slots[0] = if item.is_empty() { Stack::default() } else { Stack::new(by_name(self.land.blocks(), item).unwrap_or_else(|| panic!("{item}")), 1) };
        self.sim.inventory.held = 0;
        // Water may have carried the player off.
        (self.sim.player.pos, self.sim.player.velocity) = ([0.5, 64.0, 0.5], [0.0; 3]);
        self.aim(std::array::from_fn(|i| p[i] as f64 + look[i]));
        self.wait(1);
        self.sim.tick(&mut self.land, &Input::default(), &Act { use_: true, use_now: true, ..Default::default() });
        self.wait(1);
    }
    pub fn aim(&mut self, to: [f64; 3]) {
        let eye = self.sim.eye();
        let d: [f64; 3] = std::array::from_fn(|i| to[i] - eye[i]);
        self.sim.player.yaw = (-d[0]).atan2(d[2]) as f32;
        self.sim.player.pitch = (-d[1]).atan2((d[0] * d[0] + d[2] * d[2]).sqrt()) as f32;
    }
}
impl Scene {
    pub fn thing(&self, name: &str, count: u8) -> Stack {
        Stack::new(by_name(self.land.blocks(), name).unwrap(), count)
    }
    pub fn hold(&mut self, p: [i32; 3], places: usize, what: &[(&str, u8)]) {
        let mut store = Store::new(false, places);
        for (i, w) in what.iter().enumerate() {
            store.items[i] = self.thing(w.0, w.1);
        }
        self.sim.stores.insert(p, store);
    }
    pub fn count(&self, p: [i32; 3]) -> i32 {
        self.sim.stores.get(&p).map_or(0, |s| s.items.iter().map(|i| i.count as i32).sum())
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
