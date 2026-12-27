//! The creatures of the overworld and the numbers Minecraft gives each: its entity types, attributes and sounds, as
//! Horizon's `mobs/species.rs` and the game's own tables have them.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Species {
    Pig, Cow, Sheep, Chicken, Zombie, Skeleton, Spider, Creeper, Mooshroom, Rabbit,
    Horse, Donkey, Mule, SkeletonHorse, ZombieHorse, Llama, TraderLlama, Goat, Panda, PolarBear,
    Fox, Wolf, Cat, Ocelot, Parrot, Bee, Turtle, Armadillo, Camel, Frog,
    Tadpole, Axolotl, Squid, GlowSquid, Cod, Salmon, TropicalFish, Pufferfish, Dolphin, Nautilus,
    ZombieNautilus, Bat, Allay, Villager, WanderingTrader, IronGolem, Husk, Drowned, Frostbite, ZombieVillager,
    Stray, Bogged, Parched, CaveSpider, Enderman, Silverfish, Slime, SulfurCube, Witch, Phantom,
    Guardian, ElderGuardian, Pillager, Vindicator, Evoker, Vex, Ravager, Warden, Breeze, Creaking,
}

/// What the game counts together when it decides whether there is room for more: `MobCategory`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Creature,
    Monster,
    Ambient,
    Axolotl,
    Cave,
    Water,
    Fish,
    /// Villagers and golems, which never appear by themselves.
    People,
}
/// How it gets about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    Walk,
    /// Rabbits.
    Hop,
    /// Slimes and sulfur cubes.
    Cube,
    Fish,
    Squid,
    /// Dolphins and nautiluses.
    Swim,
    /// Walks on land and under water.
    Both,
    Fly,
    /// Bats.
    Flutter,
    /// Phantoms.
    Swoop,
    /// Vexes, through walls.
    Ghost,
    /// Guardians.
    Guard,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Young {
    None,
    /// Its width, height and the height of its eyes.
    Of(f32, f32, f32),
}

pub struct Kind {
    pub name: &'static str,
    pub width: f32,
    pub height: f32,
    pub eye: f32,
    pub health: f32,
    pub speed: f32,
    pub damage: f32,
    pub armor: f32,
    /// How far it notices what it hunts.
    pub range: f32,
    /// How much of a push it withstands.
    pub firm: f32,
    pub class: Class,
    pub goes: Goes,
    pub young: Young,
    pub undead: bool,
    /// No fall hurts it.
    pub light: bool,
    /// How long it is quiet for: `getAmbientSoundInterval`.
    pub talk: i32,
    /// Its voice when idle, hurt and dying, and its steps; empty where it has none.
    pub voice: [&'static str; 3],
    pub step: &'static str,
    pub food: &'static [&'static str],
}
impl Kind {
    pub fn hostile(&self) -> bool {
        matches!(self.class, Class::Monster)
    }
}

const PIG_FOOD: &[&str] = &["carrot", "potato", "beetroot"];
const COW_FOOD: &[&str] = &["wheat"];
const CHICKEN_FOOD: &[&str] = &["wheat_seeds", "melon_seeds", "pumpkin_seeds", "beetroot_seeds", "torchflower_seeds", "pitcher_pod"];
const RABBIT_FOOD: &[&str] = &["carrot", "golden_carrot", "dandelion"];
const HORSE_FOOD: &[&str] = &["wheat", "sugar", "hay_block", "apple", "carrot", "golden_carrot", "golden_apple", "enchanted_golden_apple"];
const ZOMBIE_HORSE_FOOD: &[&str] = &["red_mushroom"];
const LLAMA_FOOD: &[&str] = &["wheat", "hay_block"];
const PANDA_FOOD: &[&str] = &["bamboo"];
const FOX_FOOD: &[&str] = &["sweet_berries", "glow_berries"];
const WOLF_FOOD: &[&str] = &["beef", "chicken", "cooked_beef", "cooked_chicken", "cooked_mutton", "cooked_porkchop", "cooked_rabbit", "mutton", "porkchop", "rabbit", "rotten_flesh", "cod", "cooked_cod", "salmon", "cooked_salmon", "tropical_fish", "pufferfish", "rabbit_stew"];
const CAT_FOOD: &[&str] = &["cod", "salmon"];
const BEE_FOOD: &[&str] = &["dandelion", "open_eyeblossom", "poppy", "blue_orchid", "allium", "azure_bluet", "red_tulip", "orange_tulip", "white_tulip", "pink_tulip", "oxeye_daisy", "cornflower", "lily_of_the_valley", "wither_rose", "torchflower", "sunflower", "lilac", "peony", "rose_bush", "pitcher_plant", "flowering_azalea_leaves", "flowering_azalea", "mangrove_propagule", "cherry_leaves", "pink_petals", "wildflowers", "chorus_flower", "spore_blossom", "cactus_flower"];
const TURTLE_FOOD: &[&str] = &["seagrass"];
const ARMADILLO_FOOD: &[&str] = &["spider_eye"];
const CAMEL_FOOD: &[&str] = &["cactus"];
const FROG_FOOD: &[&str] = &["slime_ball"];
const AXOLOTL_FOOD: &[&str] = &["tropical_fish_bucket"];
const NAUTILUS_FOOD: &[&str] = &["cod", "cooked_cod", "salmon", "cooked_salmon", "pufferfish", "tropical_fish", "pufferfish_bucket", "cod_bucket", "salmon_bucket", "tropical_fish_bucket"];

#[allow(clippy::too_many_arguments)]
const fn k(name: &'static str, [width, height, eye]: [f32; 3], [health, speed, damage, armor, range, firm]: [f32; 6], class: Class, goes: Goes, young: Young, undead: bool, light: bool, talk: i32, voice: [&'static str; 3], step: &'static str, food: &'static [&'static str]) -> Kind {
    Kind { name, width, height, eye, health, speed, damage, armor, range, firm, class, goes, young, undead, light, talk, voice, step, food }
}

impl Species {
    pub const ALL: [Species; COUNT] = [
        Self::Pig, Self::Cow, Self::Sheep, Self::Chicken, Self::Zombie, Self::Skeleton, Self::Spider, Self::Creeper, Self::Mooshroom, Self::Rabbit,
        Self::Horse, Self::Donkey, Self::Mule, Self::SkeletonHorse, Self::ZombieHorse, Self::Llama, Self::TraderLlama, Self::Goat, Self::Panda, Self::PolarBear,
        Self::Fox, Self::Wolf, Self::Cat, Self::Ocelot, Self::Parrot, Self::Bee, Self::Turtle, Self::Armadillo, Self::Camel, Self::Frog,
        Self::Tadpole, Self::Axolotl, Self::Squid, Self::GlowSquid, Self::Cod, Self::Salmon, Self::TropicalFish, Self::Pufferfish, Self::Dolphin, Self::Nautilus,
        Self::ZombieNautilus, Self::Bat, Self::Allay, Self::Villager, Self::WanderingTrader, Self::IronGolem, Self::Husk, Self::Drowned, Self::Frostbite, Self::ZombieVillager,
        Self::Stray, Self::Bogged, Self::Parched, Self::CaveSpider, Self::Enderman, Self::Silverfish, Self::Slime, Self::SulfurCube, Self::Witch, Self::Phantom,
        Self::Guardian, Self::ElderGuardian, Self::Pillager, Self::Vindicator, Self::Evoker, Self::Vex, Self::Ravager, Self::Warden, Self::Breeze, Self::Creaking,
    ];
    pub fn name(self) -> &'static str {
        self.kind().name
    }
    /// Those of the game's class `Zombie`.
    pub fn zombie(self) -> bool {
        matches!(self, Self::Zombie | Self::Husk | Self::Drowned | Self::Frostbite | Self::ZombieVillager)
    }
    /// Those of its class `AbstractIllager`, and with them the others that go on raids.
    pub fn illager(self) -> bool {
        matches!(self, Self::Pillager | Self::Vindicator | Self::Evoker)
    }
    pub fn raider(self) -> bool {
        self.illager() || matches!(self, Self::Witch | Self::Ravager)
    }
    /// Those of its class `Monster`: neither slimes nor phantoms, which are `Enemy` alone.
    pub fn monster(self) -> bool {
        self.kind().hostile() && !matches!(self, Self::Slime | Self::SulfurCube | Self::Phantom | Self::ZombieHorse | Self::ZombieNautilus)
    }
    pub fn by_name(n: &str) -> Option<Self> {
        // Up to 0.6 the creeper was called so here.
        let n = if n == "puffer" { "creeper" } else { n.strip_prefix("minecraft:").unwrap_or(n) };
        Self::ALL.into_iter().find(|s| s.name() == n)
    }
    /// Those this project has pictures of its own for, where the game's are not there.
    pub fn own(self) -> bool {
        (self as usize) < 8
    }
    pub fn kind(self) -> &'static Kind {
        static KINDS: [Kind; COUNT] = [
            k("pig", [0.9, 0.9, 0.765], [10.0, 0.25, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.45, 0.45, 0.4062), false, false, 120, ["entity.pig.ambient", "entity.pig.hurt", "entity.pig.death"], "entity.pig.step", PIG_FOOD),
            k("cow", [0.9, 1.4, 1.3], [10.0, 0.2, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.45, 0.7, 0.69), false, false, 120, ["entity.cow.ambient", "entity.cow.hurt", "entity.cow.death"], "entity.cow.step", COW_FOOD),
            k("sheep", [0.9, 1.3, 1.235], [8.0, 0.23, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.45, 0.65, 0.6562), false, false, 120, ["entity.sheep.ambient", "entity.sheep.hurt", "entity.sheep.death"], "entity.sheep.step", COW_FOOD),
            k("chicken", [0.4, 0.7, 0.644], [4.0, 0.25, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.3, 0.4, 0.2812), false, true, 120, ["entity.chicken.ambient", "entity.chicken.hurt", "entity.chicken.death"], "entity.chicken.step", CHICKEN_FOOD),
            k("zombie", [0.6, 1.95, 1.74], [20.0, 0.23, 3.0, 2.0, 35.0, 0.0], Class::Monster, Goes::Walk, Young::Of(0.49, 0.98, 0.775), true, false, 80, ["entity.zombie.ambient", "entity.zombie.hurt", "entity.zombie.death"], "entity.zombie.step", &[]),
            k("skeleton", [0.6, 1.99, 1.74], [20.0, 0.25, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, true, false, 80, ["entity.skeleton.ambient", "entity.skeleton.hurt", "entity.skeleton.death"], "entity.skeleton.step", &[]),
            k("spider", [1.4, 0.9, 0.65], [16.0, 0.3, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.spider.ambient", "entity.spider.hurt", "entity.spider.death"], "entity.spider.step", &[]),
            k("creeper", [0.6, 1.7, 1.445], [20.0, 0.25, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["", "entity.creeper.hurt", "entity.creeper.death"], "", &[]),
            k("mooshroom", [0.9, 1.4, 1.3], [10.0, 0.2, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.45, 0.7, 0.69), false, false, 120, ["entity.cow.ambient", "entity.cow.hurt", "entity.cow.death"], "entity.cow.step", COW_FOOD),
            k("rabbit", [0.49, 0.6, 0.59], [3.0, 0.3, 3.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Hop, Young::Of(0.24, 0.4, 0.39), false, false, 120, ["entity.rabbit.ambient", "entity.rabbit.hurt", "entity.rabbit.death"], "", RABBIT_FOOD),
            k("horse", [1.3965, 1.6, 1.52], [53.0, 0.225, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.9775, 1.12, 1.064), false, false, 400, ["entity.horse.ambient", "entity.horse.hurt", "entity.horse.death"], "entity.horse.step", HORSE_FOOD),
            k("donkey", [1.3965, 1.5, 1.425], [53.0, 0.175, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.6982, 0.75, 0.7125), false, false, 400, ["entity.donkey.ambient", "entity.donkey.hurt", "entity.donkey.death"], "entity.horse.step", HORSE_FOOD),
            k("mule", [1.3965, 1.6, 1.52], [53.0, 0.175, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.6982, 0.8, 0.76), false, false, 400, ["entity.mule.ambient", "entity.mule.hurt", "entity.mule.death"], "entity.horse.step", HORSE_FOOD),
            k("skeleton_horse", [1.3965, 1.6, 1.52], [15.0, 0.2, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.9775, 1.12, 1.064), true, false, 400, ["entity.skeleton_horse.ambient", "entity.skeleton_horse.hurt", "entity.skeleton_horse.death"], "entity.horse.step", &[]),
            k("zombie_horse", [1.3965, 1.6, 1.52], [25.0, 0.225, 0.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::Of(0.9775, 1.12, 1.064), true, false, 400, ["entity.zombie_horse.ambient", "entity.zombie_horse.hurt", "entity.zombie_horse.death"], "entity.horse.step", ZOMBIE_HORSE_FOOD),
            k("llama", [0.9, 1.87, 1.7765], [53.0, 0.175, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.45, 0.935, 0.8882), false, false, 400, ["entity.llama.ambient", "entity.llama.hurt", "entity.llama.death"], "entity.llama.step", LLAMA_FOOD),
            k("trader_llama", [0.9, 1.87, 1.7765], [53.0, 0.175, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.45, 0.935, 0.8882), false, false, 400, ["entity.llama.ambient", "entity.llama.hurt", "entity.llama.death"], "entity.llama.step", LLAMA_FOOD),
            k("goat", [0.9, 1.3, 1.105], [10.0, 0.2, 2.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.45, 0.65, 0.5938), false, false, 120, ["entity.goat.ambient", "entity.goat.hurt", "entity.goat.death"], "entity.goat.step", COW_FOOD),
            k("panda", [1.3, 1.25, 1.0625], [20.0, 0.15, 6.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.65, 0.625, 0.2812), false, false, 120, ["entity.panda.ambient", "entity.panda.hurt", "entity.panda.death"], "entity.panda.step", PANDA_FOOD),
            k("polar_bear", [1.4, 1.4, 1.19], [30.0, 0.25, 6.0, 0.0, 20.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.7, 0.7, 0.3438), false, false, 120, ["entity.polar_bear.ambient", "entity.polar_bear.hurt", "entity.polar_bear.death"], "entity.polar_bear.step", &[]),
            k("fox", [0.6, 0.7, 0.4], [10.0, 0.3, 2.0, 0.0, 32.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.36, 0.42, 0.3438), false, false, 120, ["entity.fox.ambient", "entity.fox.hurt", "entity.fox.death"], "", FOX_FOOD),
            k("wolf", [0.6, 0.85, 0.68], [8.0, 0.3, 4.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.3, 0.425, 0.3438), false, false, 120, ["entity.wolf.ambient", "entity.wolf.hurt", "entity.wolf.death"], "entity.wolf.step", WOLF_FOOD),
            k("cat", [0.6, 0.7, 0.35], [10.0, 0.3, 3.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.3, 0.35, 0.3438), false, true, 120, ["entity.cat.ambient", "entity.cat.hurt", "entity.cat.death"], "", CAT_FOOD),
            k("ocelot", [0.6, 0.7, 0.595], [10.0, 0.3, 3.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.3, 0.35, 0.3438), false, true, 900, ["entity.ocelot.ambient", "entity.ocelot.hurt", "entity.ocelot.death"], "", CAT_FOOD),
            k("parrot", [0.5, 0.9, 0.54], [6.0, 0.2, 3.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Fly, Young::None, false, true, 120, ["entity.parrot.ambient", "entity.parrot.hurt", "entity.parrot.death"], "entity.parrot.step", CHICKEN_FOOD),
            k("bee", [0.55, 0.5, 0.3], [10.0, 0.3, 2.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Fly, Young::Of(0.275, 0.25, 0.15), false, true, 120, ["", "entity.bee.hurt", "entity.bee.death"], "", BEE_FOOD),
            k("turtle", [1.2, 0.4, 0.34], [30.0, 0.25, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Both, Young::Of(0.36, 0.12, 0.102), false, false, 200, ["entity.turtle.ambient_land", "entity.turtle.hurt", "entity.turtle.death"], "entity.turtle.shamble", TURTLE_FOOD),
            k("armadillo", [0.7, 0.65, 0.26], [12.0, 0.14, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.42, 0.39, 0.2188), false, false, 120, ["entity.armadillo.ambient", "entity.armadillo.hurt", "entity.armadillo.death"], "entity.armadillo.step", ARMADILLO_FOOD),
            k("camel", [1.7, 2.375, 2.275], [32.0, 0.09, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::Of(0.95, 1.4, 1.38), false, false, 400, ["entity.camel.ambient", "entity.camel.hurt", "entity.camel.death"], "entity.camel.step", CAMEL_FOOD),
            k("frog", [0.5, 0.5, 0.425], [10.0, 1.0, 10.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Both, Young::None, false, false, 120, ["entity.frog.ambient", "entity.frog.hurt", "entity.frog.death"], "entity.frog.step", FROG_FOOD),
            k("tadpole", [0.4, 0.3, 0.195], [6.0, 1.0, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Fish, Young::None, false, false, 120, ["", "entity.tadpole.hurt", "entity.tadpole.death"], "", FROG_FOOD),
            k("axolotl", [0.75, 0.42, 0.2751], [14.0, 1.0, 2.0, 0.0, 16.0, 0.0], Class::Axolotl, Goes::Both, Young::Of(0.375, 0.21, 0.0938), false, false, 120, ["entity.axolotl.idle_water", "entity.axolotl.hurt", "entity.axolotl.death"], "", AXOLOTL_FOOD),
            k("squid", [0.8, 0.8, 0.4], [10.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Water, Goes::Squid, Young::Of(0.5, 0.5, 0.37), false, false, 120, ["entity.squid.ambient", "entity.squid.hurt", "entity.squid.death"], "", &[]),
            k("glow_squid", [0.8, 0.8, 0.4], [10.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Cave, Goes::Squid, Young::Of(0.5, 0.5, 0.37), false, false, 120, ["entity.glow_squid.ambient", "entity.glow_squid.hurt", "entity.glow_squid.death"], "", &[]),
            k("cod", [0.5, 0.3, 0.195], [3.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Fish, Goes::Fish, Young::None, false, false, 120, ["entity.cod.ambient", "entity.cod.hurt", "entity.cod.death"], "", &[]),
            k("salmon", [0.7, 0.4, 0.26], [3.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Fish, Goes::Fish, Young::None, false, false, 120, ["entity.salmon.ambient", "entity.salmon.hurt", "entity.salmon.death"], "", &[]),
            k("tropical_fish", [0.5, 0.4, 0.26], [3.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Fish, Goes::Fish, Young::None, false, false, 120, ["entity.tropical_fish.ambient", "entity.tropical_fish.hurt", "entity.tropical_fish.death"], "", &[]),
            k("pufferfish", [0.7, 0.7, 0.455], [3.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Fish, Goes::Fish, Young::None, false, false, 120, ["", "entity.puffer_fish.hurt", "entity.puffer_fish.death"], "", &[]),
            k("dolphin", [0.9, 0.6, 0.3], [10.0, 1.2, 3.0, 0.0, 16.0, 0.0], Class::Water, Goes::Swim, Young::Of(0.585, 0.39, 0.0938), false, false, 120, ["entity.dolphin.ambient_water", "entity.dolphin.hurt", "entity.dolphin.death"], "", &[]),
            k("nautilus", [0.875, 0.95, 0.2751], [15.0, 1.0, 3.0, 0.0, 16.0, 0.3], Class::Water, Goes::Swim, Young::Of(0.4375, 0.475, 0.1376), false, false, 80, ["entity.nautilus.ambient", "entity.nautilus.hurt", "entity.nautilus.death"], "", NAUTILUS_FOOD),
            k("zombie_nautilus", [0.875, 0.95, 0.2751], [15.0, 1.1, 3.0, 0.0, 16.0, 0.3], Class::Monster, Goes::Swim, Young::None, true, false, 80, ["entity.zombie_nautilus.ambient", "entity.zombie_nautilus.hurt", "entity.zombie_nautilus.death"], "", NAUTILUS_FOOD),
            k("bat", [0.5, 0.9, 0.45], [6.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Ambient, Goes::Flutter, Young::None, false, true, 80, ["entity.bat.ambient", "entity.bat.hurt", "entity.bat.death"], "", &[]),
            k("allay", [0.35, 0.6, 0.36], [20.0, 0.1, 2.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Fly, Young::None, false, true, 80, ["entity.allay.ambient_without_item", "entity.allay.hurt", "entity.allay.death"], "", &[]),
            k("villager", [0.6, 1.95, 1.62], [20.0, 0.5, 0.0, 0.0, 16.0, 0.0], Class::People, Goes::Walk, Young::Of(0.49, 0.98, 0.63), false, false, 80, ["entity.villager.ambient", "entity.villager.hurt", "entity.villager.death"], "", &[]),
            k("wandering_trader", [0.6, 1.95, 1.62], [20.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Creature, Goes::Walk, Young::None, false, false, 120, ["entity.wandering_trader.ambient", "entity.wandering_trader.hurt", "entity.wandering_trader.death"], "", &[]),
            k("iron_golem", [1.4, 2.7, 2.295], [100.0, 0.25, 15.0, 0.0, 16.0, 1.0], Class::People, Goes::Walk, Young::None, false, true, 120, ["", "entity.iron_golem.hurt", "entity.iron_golem.death"], "entity.iron_golem.step", &[]),
            k("husk", [0.6, 1.95, 1.74], [20.0, 0.23, 3.0, 2.0, 35.0, 0.0], Class::Monster, Goes::Walk, Young::Of(0.49, 0.98, 0.825), true, false, 80, ["entity.husk.ambient", "entity.husk.hurt", "entity.husk.death"], "entity.husk.step", &[]),
            k("drowned", [0.6, 1.95, 1.74], [20.0, 0.23, 3.0, 2.0, 35.0, 0.0], Class::Monster, Goes::Both, Young::Of(0.49, 0.98, 0.775), true, false, 80, ["entity.drowned.ambient", "entity.drowned.hurt", "entity.drowned.death"], "entity.drowned.step", &[]),
            k("frostbite", [0.6, 1.95, 1.74], [24.0, 0.21, 3.0, 2.0, 35.0, 0.0], Class::Monster, Goes::Walk, Young::Of(0.49, 0.98, 0.775), true, false, 80, ["entity.frostbite.ambient", "entity.frostbite.hurt", "entity.frostbite.death"], "entity.frostbite.step", &[]),
            k("zombie_villager", [0.6, 1.95, 1.74], [20.0, 0.23, 3.0, 2.0, 35.0, 0.0], Class::Monster, Goes::Walk, Young::Of(0.49, 0.98, 0.67), true, false, 80, ["entity.zombie_villager.ambient", "entity.zombie_villager.hurt", "entity.zombie_villager.death"], "entity.zombie_villager.step", &[]),
            k("stray", [0.6, 1.99, 1.74], [20.0, 0.25, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, true, false, 80, ["entity.stray.ambient", "entity.stray.hurt", "entity.stray.death"], "entity.stray.step", &[]),
            k("bogged", [0.6, 1.99, 1.74], [16.0, 0.25, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, true, false, 80, ["entity.bogged.ambient", "entity.bogged.hurt", "entity.bogged.death"], "entity.bogged.step", &[]),
            k("parched", [0.6, 1.99, 1.74], [16.0, 0.25, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, true, false, 80, ["entity.parched.ambient", "entity.parched.hurt", "entity.parched.death"], "entity.parched.step", &[]),
            k("cave_spider", [0.7, 0.5, 0.45], [12.0, 0.3, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.spider.ambient", "entity.spider.hurt", "entity.spider.death"], "entity.spider.step", &[]),
            k("enderman", [0.6, 2.9, 2.55], [40.0, 0.3, 7.0, 0.0, 64.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.enderman.ambient", "entity.enderman.hurt", "entity.enderman.death"], "", &[]),
            k("silverfish", [0.4, 0.3, 0.13], [8.0, 0.25, 1.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.silverfish.ambient", "entity.silverfish.hurt", "entity.silverfish.death"], "entity.silverfish.step", &[]),
            k("slime", [0.52, 0.52, 0.325], [20.0, 0.7, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Cube, Young::None, false, false, 80, ["", "entity.slime.hurt", "entity.slime.death"], "", &[]),
            k("sulfur_cube", [0.49, 0.49, 0.175], [20.0, 0.7, 0.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Cube, Young::None, false, false, 80, ["", "entity.sulfur_cube.hurt", "entity.sulfur_cube.death"], "", &[]),
            k("witch", [0.6, 1.95, 1.62], [26.0, 0.25, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.witch.ambient", "entity.witch.hurt", "entity.witch.death"], "", &[]),
            k("phantom", [0.9, 0.5, 0.175], [20.0, 0.7, 2.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Swoop, Young::None, true, true, 80, ["entity.phantom.ambient", "entity.phantom.hurt", "entity.phantom.death"], "", &[]),
            k("guardian", [0.85, 0.85, 0.425], [30.0, 0.5, 6.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Guard, Young::None, false, false, 160, ["entity.guardian.ambient", "entity.guardian.hurt", "entity.guardian.death"], "", &[]),
            k("elder_guardian", [1.9975, 1.9975, 0.9988], [80.0, 0.3, 8.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Guard, Young::None, false, false, 160, ["entity.elder_guardian.ambient", "entity.elder_guardian.hurt", "entity.elder_guardian.death"], "", &[]),
            k("pillager", [0.6, 1.95, 1.6575], [24.0, 0.35, 5.0, 0.0, 32.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.pillager.ambient", "entity.pillager.hurt", "entity.pillager.death"], "", &[]),
            k("vindicator", [0.6, 1.95, 1.6575], [24.0, 0.35, 5.0, 0.0, 12.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.vindicator.ambient", "entity.vindicator.hurt", "entity.vindicator.death"], "", &[]),
            k("evoker", [0.6, 1.95, 1.6575], [24.0, 0.5, 2.0, 0.0, 12.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.evoker.ambient", "entity.evoker.hurt", "entity.evoker.death"], "", &[]),
            k("vex", [0.4, 0.8, 0.5188], [14.0, 0.7, 4.0, 0.0, 16.0, 0.0], Class::Monster, Goes::Ghost, Young::None, false, false, 80, ["entity.vex.ambient", "entity.vex.hurt", "entity.vex.death"], "", &[]),
            k("ravager", [1.95, 2.2, 1.87], [100.0, 0.3, 12.0, 0.0, 32.0, 0.75], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.ravager.ambient", "entity.ravager.hurt", "entity.ravager.death"], "entity.ravager.step", &[]),
            k("warden", [0.9, 2.9, 2.465], [500.0, 0.3, 30.0, 0.0, 24.0, 1.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.warden.ambient", "entity.warden.hurt", "entity.warden.death"], "", &[]),
            k("breeze", [0.6, 1.77, 1.3452], [30.0, 0.63, 3.0, 0.0, 24.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, true, 80, ["entity.breeze.idle_ground", "entity.breeze.hurt", "entity.breeze.death"], "", &[]),
            k("creaking", [0.9, 2.7, 2.3], [1.0, 0.4, 3.0, 0.0, 32.0, 0.0], Class::Monster, Goes::Walk, Young::None, false, false, 80, ["entity.creaking.ambient", "entity.generic.hurt", "entity.creaking.death"], "entity.creaking.step", &[]),
        ];
        &KINDS[self as usize]
    }
}
pub const COUNT: usize = 70;
