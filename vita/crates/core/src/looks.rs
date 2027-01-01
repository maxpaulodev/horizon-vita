//! What each mob is drawn with: which of the game's models, which skins on them, in which colours. The names are the
//! game's own; the choices are those of its renderers, after Horizon's `mobs/render.rs`.
use crate::anim::key;
use crate::items::Stack;
use crate::math::Vec3;
use crate::mobs::{Mob, Species, flag};

/// One layer of a mob.
#[derive(Clone, Copy, Debug)]
pub struct Dress {
    pub model: u32,
    pub skin: u32,
    pub color: Vec3,
    /// Seen as bright in the dark as by day.
    pub bright: bool,
    pub alpha: u8,
}

/// `DyeColor.getTextureDiffuseColor`, white first.
pub const DYES: [u32; 16] = [0xf9fffe, 0xf9801d, 0xc74ebd, 0x3ab3da, 0xfed83d, 0x80c71f, 0xf38baa, 0x474f52, 0x9d9d97, 0x169c9c, 0x8932b8, 0x3c44aa, 0x835432, 0x5e7c16, 0xb02e26, 0x1d1d21];
/// Their names, in the same order.
pub const COLORS: [&str; 16] = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"];
pub fn dye(i: u8) -> Vec3 {
    let c = DYES[i as usize % 16];
    [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)
}
/// `Sheep.createSheepColor`: three quarters of the dye, and white a little off white.
pub fn wool(i: u8) -> Vec3 {
    if i == 0 { [0.9019608; 3] } else { dye(i).map(|v| v * 0.75) }
}

const PANDAS: [&str; 7] = ["normal", "lazy", "worried", "playful", "brown", "weak", "aggressive"];
pub const TYPES: [&str; 7] = ["plains", "desert", "jungle", "savanna", "snow", "swamp", "taiga"];
/// Villagers' trades; the first is none.
pub const TRADES: [&str; 15] = ["none", "armorer", "butcher", "cartographer", "cleric", "farmer", "fisherman", "fletcher", "leatherworker", "librarian", "mason", "nitwit", "shepherd", "toolsmith", "weaponsmith"];
/// Trades whose hat takes the place of whatever people of their region wear; a butcher's headband only of whole hats.
const HATS: [&str; 5] = ["farmer", "fisherman", "fletcher", "librarian", "shepherd"];
pub const CATS: [&str; 11] = ["tabby", "black", "red", "siamese", "british_shorthair", "calico", "persian", "ragdoll", "white", "jellie", "all_black"];
pub const WOLVES: [&str; 9] = ["pale", "woods", "ashen", "black", "chestnut", "rusty", "spotted", "striped", "snowy"];

/// The layers of a mob, from the innermost.
pub fn dress(m: &Mob, out: &mut Vec<Dress>) {
    use Species as S;
    let baby = m.baby();
    let white = [1.0; 3];
    let young = if baby { "_baby" } else { "" };
    let name = m.species.name();
    let i = m.look as usize;
    let climate = ["temperate", "warm", "cold"][i.min(2)];
    let mut text = String::new();
    // A name put together, without a new string each time.
    macro_rules! join {
        ($($part:expr),*) => {{
            text.clear();
            $(text.push_str($part);)*
            text.as_str()
        }};
    }
    macro_rules! plain {
        ($skin:expr) => {{
            let model = key(join!(name, young, "#main"));
            let skin = key(join!($skin, young));
            out.push(Dress { model, skin, color: white, bright: false, alpha: 255 });
        }};
    }
    macro_rules! put {
        ($model:expr, $skin:expr, $color:expr, $bright:expr, $alpha:expr) => {
            out.push(Dress { model: key($model), skin: key($skin), color: $color, bright: $bright, alpha: $alpha })
        };
    }
    match m.species {
        S::Pig | S::Chicken => {
            let model = key(if baby { join!(name, "_baby#main") } else if i >= 2 { join!("cold_", name, "#main") } else { join!(name, "#main") });
            out.push(Dress { model, skin: key(join!(name, "/", name, "_", climate, young)), color: white, bright: false, alpha: 255 });
        }
        S::Cow => {
            let model = key(join!(["", "warm_", "cold_"][i.min(2)], "cow", young, "#main"));
            out.push(Dress { model, skin: key(join!("cow/cow_", climate, young)), color: white, bright: false, alpha: 255 });
        }
        S::Mooshroom => plain!(if i == 1 { "cow/mooshroom_brown" } else { "cow/mooshroom_red" }),
        S::Sheep => {
            plain!("sheep/sheep");
            let color = wool(m.color);
            if !m.is(flag::SHORN) {
                if baby { put!("sheep_baby#wool", "sheep/sheep_wool_baby", color, false, 255) } else { put!("sheep#wool", "sheep/sheep_wool", color, false, 255) }
            } else if !baby && m.color != 0 {
                put!("sheep#wool_undercoat", "sheep/sheep_wool_undercoat", color, false, 255);
            }
        }
        S::Rabbit => plain!(["rabbit/rabbit_brown", "rabbit/rabbit_white", "rabbit/rabbit_black", "rabbit/rabbit_white_splotched", "rabbit/rabbit_gold", "rabbit/rabbit_salt"][i.min(5)]),
        S::Horse => {
            plain!(["horse/horse_white", "horse/horse_creamy", "horse/horse_chestnut", "horse/horse_brown", "horse/horse_black", "horse/horse_gray", "horse/horse_darkbrown"][i.min(6)]);
            if !m.color.is_multiple_of(5) {
                plain!(["horse/horse_markings_white", "horse/horse_markings_whitefield", "horse/horse_markings_whitedots", "horse/horse_markings_blackdots"][m.color as usize % 5 - 1]);
            }
        }
        S::Donkey => plain!("horse/donkey"),
        S::Mule => plain!("horse/mule"),
        S::SkeletonHorse => plain!("horse/horse_skeleton"),
        S::ZombieHorse => plain!("horse/horse_zombie"),
        S::Llama | S::TraderLlama => {
            let (model, skin) = (key(join!("llama", young, "#main")), key(join!(["llama/llama_creamy", "llama/llama_white", "llama/llama_brown", "llama/llama_gray"][i.min(3)], young)));
            out.push(Dress { model, skin, color: white, bright: false, alpha: 255 });
            if m.species == S::TraderLlama {
                let (model, skin) = (key(join!("llama", young, "#decor")), key(join!("equipment/llama_body/trader_llama", young)));
                out.push(Dress { model, skin, color: white, bright: false, alpha: 255 });
            }
        }
        S::Goat => plain!("goat/goat"),
        S::Panda => {
            let p = PANDAS[i.min(6)];
            let skin = key(match (i, baby) { (0, false) => "panda/panda", (0, true) => "panda/panda_baby", (_, false) => join!("panda/panda_", p), (_, true) => join!("panda/", p, "_panda_baby") });
            out.push(Dress { model: key(join!("panda", young, "#main")), skin, color: white, bright: false, alpha: 255 });
        }
        S::PolarBear => plain!("bear/polarbear"),
        S::Fox => plain!(match (i, m.is(flag::SLEEP)) { (0, false) => "fox/fox", (0, true) => "fox/fox_sleep", (_, false) => "fox/fox_snow", _ => "fox/fox_snow_sleep" }),
        S::Wolf => {
            let w = WOLVES[i.min(8)];
            let (tame, mood) = (m.is(flag::TAME), if m.is(flag::TAME) { "_tame" } else if m.is(flag::ANGRY) { "_angry" } else { "" });
            let (model, skin) = (key(join!("wolf", young, "#main")), key(join!("wolf/wolf", if i == 0 { "" } else { "_" }, if i == 0 { "" } else { w }, mood, young)));
            out.push(Dress { model, skin, color: white, bright: false, alpha: 255 });
            if tame {
                out.push(Dress { model, skin: key(join!("wolf/wolf_collar", young)), color: dye(m.color), bright: false, alpha: 255 });
            }
        }
        S::Cat => {
            let (model, skin) = (key(join!("cat", young, "#main")), key(join!("cat/cat_", CATS[i.min(10)], young)));
            out.push(Dress { model, skin, color: white, bright: false, alpha: 255 });
            if m.is(flag::TAME) {
                let (model, skin) = (key(join!("cat", young, "#collar")), key(join!("cat/cat_collar", young)));
                out.push(Dress { model, skin, color: dye(m.color), bright: false, alpha: 255 });
            }
        }
        S::Ocelot => plain!("cat/ocelot"),
        S::Parrot => put!("parrot#main", ["parrot/parrot_red_blue", "parrot/parrot_blue", "parrot/parrot_green", "parrot/parrot_yellow_blue", "parrot/parrot_grey"][i.min(4)], white, false, 255),
        S::Bee => plain!(match (m.is(flag::ANGRY), m.is(flag::NECTAR)) { (false, false) => "bee/bee", (true, false) => "bee/bee_angry", (false, true) => "bee/bee_nectar", _ => "bee/bee_angry_nectar" }),
        S::Turtle => plain!("turtle/turtle"),
        S::Armadillo => plain!("armadillo/armadillo"),
        S::Camel => plain!("camel/camel"),
        S::Frog => put!("frog#main", ["frog/frog_temperate", "frog/frog_warm", "frog/frog_cold"][i.min(2)], white, false, 255),
        S::Tadpole => put!("tadpole#main", "tadpole/tadpole", white, false, 255),
        S::Axolotl => plain!(["axolotl/axolotl_lucy", "axolotl/axolotl_wild", "axolotl/axolotl_gold", "axolotl/axolotl_cyan", "axolotl/axolotl_blue"][i.min(4)]),
        S::Squid => plain!("squid/squid"),
        S::GlowSquid => {
            plain!("squid/glow_squid");
            // It darkens for a while after a blow.
            if let Some(d) = out.last_mut() {
                d.bright = m.count[0] <= 0;
            }
        }
        S::Cod => put!("cod#main", "fish/cod", white, false, 255),
        S::Salmon => put!(["salmon_small#main", "salmon#main", "salmon_large#main"][m.size.clamp(0, 2) as usize], "fish/salmon", white, false, 255),
        S::TropicalFish => {
            let (small, n) = (i < 6, i % 6 + 1);
            let (body, over) = (dye(m.color), dye(m.second));
            let digit = ["1", "2", "3", "4", "5", "6"][n - 1];
            if small {
                put!("tropical_fish_small#main", "fish/tropical_a", body, false, 255);
                let skin = key(join!("fish/tropical_a_pattern_", digit));
                out.push(Dress { model: key("tropical_fish_small#pattern"), skin, color: over, bright: false, alpha: 255 });
            } else {
                put!("tropical_fish_large#main", "fish/tropical_b", body, false, 255);
                let skin = key(join!("fish/tropical_b_pattern_", digit));
                out.push(Dress { model: key("tropical_fish_large#pattern"), skin, color: over, bright: false, alpha: 255 });
            }
        }
        S::Pufferfish => put!(["pufferfish_small#main", "pufferfish_medium#main", "pufferfish_big#main"][m.size.clamp(0, 2) as usize], "fish/pufferfish", white, false, 255),
        S::Dolphin => plain!("dolphin/dolphin"),
        S::Nautilus => plain!("nautilus/nautilus"),
        S::ZombieNautilus => if i == 1 { put!("zombie_nautilus_coral#main", "nautilus/zombie_nautilus_coral", white, false, 255) } else { put!("zombie_nautilus#main", "nautilus/zombie_nautilus", white, false, 255) },
        S::Bat => put!("bat#main", "bat/bat", white, false, 255),
        S::Allay => put!("allay#main", "allay/allay", white, true, 255),
        S::Villager | S::ZombieVillager => {
            plain!(join_static(m.species));
            let t = TYPES[i.min(6)];
            let trade = TRADES[m.second as usize % 15];
            let model = key(join!(name, young, "#main"));
            if baby {
                out.push(Dress { model, skin: key(join!(name, "/baby/", t)), color: white, bright: false, alpha: 255 });
                return;
            }
            let on = if HATS.contains(&trade) || trade == "butcher" && matches!(t, "snow" | "desert") { key(join!(name, "_no_hat#main")) } else { model };
            out.push(Dress { model: on, skin: key(join!(name, "/type/", t)), color: white, bright: false, alpha: 255 });
            if trade != "none" {
                out.push(Dress { model, skin: key(join!(name, "/profession/", trade)), color: white, bright: false, alpha: 255 });
                // The badge at his belt tells how well he knows his trade.
                if trade != "nitwit" && m.species == S::Villager {
                    let badge = ["stone", "iron", "gold", "emerald", "diamond"][m.deals.as_ref().map_or(0, |d| d.level.clamp(1, 5) as usize - 1)];
                    out.push(Dress { model, skin: key(join!("villager", "/profession_level/", badge)), color: white, bright: false, alpha: 255 });
                }
            }
        }
        S::WanderingTrader => put!("wandering_trader#main", "wandering_trader/wandering_trader", white, false, 255),
        S::IronGolem => {
            put!("iron_golem#main", "iron_golem/iron_golem", white, false, 255);
            let left = m.health / 100.0;
            if left < 0.75 {
                put!("iron_golem#main", if left < 0.25 { "iron_golem/iron_golem_crackiness_high" } else if left < 0.5 { "iron_golem/iron_golem_crackiness_medium" } else { "iron_golem/iron_golem_crackiness_low" }, white, false, 255);
            }
        }
        S::Zombie => plain!("zombie/zombie"),
        S::Husk => plain!("zombie/husk"),
        S::Drowned => {
            plain!("zombie/drowned");
            if baby { put!("drowned_baby#outer", "zombie/drowned_outer_layer_baby", white, false, 255) } else { put!("drowned#outer", "zombie/drowned_outer_layer", white, false, 255) }
        }
        S::Frostbite => {
            plain!("zombie/frostbite");
            if !baby {
                put!("frostbite#outer", "zombie/frostbite_outer_layer", white, false, 255);
            }
        }
        S::Skeleton => put!("skeleton#main", "skeleton/skeleton", white, false, 255),
        S::Stray => {
            put!("stray#main", "skeleton/stray", white, false, 255);
            put!("stray#outer", "skeleton/stray_overlay", white, false, 255);
        }
        S::Bogged => {
            put!("bogged#main", "skeleton/bogged", white, false, 255);
            put!("bogged#outer", "skeleton/bogged_overlay", white, false, 255);
        }
        S::Parched => put!("parched#main", "skeleton/parched", white, false, 255),
        S::Creeper => put!("creeper#main", "creeper/creeper", white, false, 255),
        S::Spider => {
            put!("spider#main", "spider/spider", white, false, 255);
            put!("spider#main", "spider/spider_eyes", white, true, 255);
        }
        S::CaveSpider => {
            put!("cave_spider#main", "spider/cave_spider", white, false, 255);
            put!("cave_spider#main", "spider/spider_eyes", white, true, 255);
        }
        S::Enderman => {
            put!("enderman#main", "enderman/enderman", white, false, 255);
            put!("enderman#main", "enderman/enderman_eyes", white, true, 255);
        }
        S::Silverfish => put!("silverfish#main", "silverfish/silverfish", white, false, 255),
        S::Slime => {
            put!("slime#main", "slime/slime", white, false, 255);
            put!("slime#outer", "slime/slime", white, false, 255);
        }
        S::SulfurCube => {
            let small = m.size <= 1;
            // `SulfurCubeInnerLayer`: a block takes the place of what is inside.
            if m.is_ball() {
            } else if small { put!("sulfur_cube_small#inner", "sulfur_cube/sulfur_cube_inner_small", white, false, 255) } else { put!("sulfur_cube#inner", "sulfur_cube/sulfur_cube_inner", white, false, 255) }
            if small { put!("sulfur_cube_small#main", "sulfur_cube/sulfur_cube_outer_small", white, false, 255) } else { put!("sulfur_cube#main", "sulfur_cube/sulfur_cube_outer", white, false, 255) }
        }
        S::Witch => put!("witch#main", "witch/witch", white, false, 255),
        S::Phantom => {
            put!("phantom#main", "phantom/phantom", white, false, 255);
            put!("phantom#main", "phantom/phantom_eyes", white, true, 255);
        }
        S::Guardian => put!("guardian#main", "guardian/guardian", white, false, 255),
        S::ElderGuardian => put!("elder_guardian#main", "guardian/guardian_elder", white, false, 255),
        S::Pillager => put!("pillager#main", "illager/pillager", white, false, 255),
        S::Vindicator => put!("vindicator#main", "illager/vindicator", white, false, 255),
        S::Evoker => put!("evoker#main", "illager/evoker", white, false, 255),
        S::Vex => put!("vex#main", if m.is(flag::CHARGE) { "illager/vex_charging" } else { "illager/vex" }, white, true, 255),
        S::Ravager => put!("ravager#main", "illager/ravager", white, false, 255),
        S::Warden => {
            put!("warden#main", "warden/warden", white, false, 255);
            put!("warden#bioluminescent", "warden/warden_bioluminescent_layer", white, true, 255);
            // Its spots light up in turn, and its heart with every beat.
            let t = m.age as f32;
            let spot = |phase: f32| ((t * 0.045 + phase).cos().max(0.0) * 0.25 * 255.0 * 2.0) as u8;
            put!("warden#pulsating_spots", "warden/warden_pulsating_spots_1", white, true, spot(0.0));
            put!("warden#pulsating_spots", "warden/warden_pulsating_spots_2", white, true, spot(std::f32::consts::PI));
            put!("warden#heart", "warden/warden_heart", white, true, (m.count[5].clamp(0, 10) as f32 * 25.5) as u8);
        }
        S::Breeze => {
            put!("breeze#main", "breeze/breeze", white, false, 255);
            put!("breeze#wind", "breeze/breeze_wind", white, false, 255);
            put!("breeze#eyes", "breeze/breeze_eyes", white, true, 255);
        }
        S::Creaking => {
            put!("creaking#main", "creaking/creaking", white, false, 255);
            if m.is(flag::ANGRY) {
                put!("creaking#eyes", "creaking/creaking_eyes", white, true, 255);
            }
        }
    }
    if m.species == S::Creeper && m.is(flag::CHARGED) {
        put!("creeper#armor", "creeper/creeper_armor", white, true, 110);
    }
    // `LivingEntityRenderer.isBodyVisible`: of who is invisible one sees the eyes that glow, and what is on him.
    if m.ills.has(crate::effects::INVISIBLE) {
        out.iter_mut().filter(|d| !d.bright).for_each(|d| d.alpha = 0);
    }
    clothe(m, out);
}
/// A saddle, armour, a carpet: what it wears over its skin (`EquipmentLayerRenderer`).
fn clothe(m: &Mob, out: &mut Vec<Dress>) {
    use Species as S;
    let mut put = |model: &str, skin: &str, color: Vec3| out.push(Dress { model: key(model), skin: key(skin), color, bright: false, alpha: 255 });
    let white = [1.0; 3];
    if !m.saddle.empty() {
        let (model, skin) = match m.species {
            S::Horse => ("horse#saddle", "equipment/horse_saddle/saddle"),
            S::Donkey => ("donkey#saddle", "equipment/donkey_saddle/saddle"),
            S::Mule => ("mule#saddle", "equipment/mule_saddle/saddle"),
            S::SkeletonHorse => ("skeleton_horse#saddle", "equipment/skeleton_horse_saddle/saddle"),
            S::ZombieHorse => ("zombie_horse#saddle", "equipment/zombie_horse_saddle/saddle"),
            S::Pig => ("pig#saddle", "equipment/pig_saddle/saddle"),
            S::Camel => ("camel#saddle", "equipment/camel_saddle/saddle"),
            _ => ("nautilus#saddle", "equipment/nautilus_saddle/saddle"),
        };
        put(model, skin, white);
    }
    if !m.gear.empty() {
        let name = m.gear.info().map_or("", |i| i.name.as_str());
        let color = match m.gear.more.get().color {
            0 => 0xa06540,
            c => c,
        };
        let dyed: Vec3 = [16, 8, 0].map(|s| (color >> s & 255) as f32 / 255.0);
        match m.species {
            S::Horse | S::ZombieHorse => {
                let model = if m.species == S::Horse { "horse_armor#main" } else { "undead_horse_armor#main" };
                match name.strip_suffix("_horse_armor").unwrap_or("") {
                    "leather" => {
                        put(model, "equipment/horse_body/leather", dyed);
                        put(model, "equipment/horse_body/leather_overlay", white);
                    }
                    "golden" => put(model, "equipment/horse_body/gold", white),
                    n => put(model, &format!("equipment/horse_body/{n}"), white),
                }
            }
            S::Nautilus | S::ZombieNautilus => {
                let n = name.strip_suffix("_nautilus_armor").unwrap_or("").replace("golden", "gold");
                put("nautilus_armor#main", &format!("equipment/nautilus_body/{n}"), white);
            }
            S::Llama | S::TraderLlama if !m.baby() => put("llama#decor", &format!("equipment/llama_body/{}", name.trim_end_matches("_carpet")), white),
            S::Wolf => {
                put("wolf_armor#main", "equipment/wolf_body/armadillo_scute", white);
                if m.gear.more.get().color != 0 {
                    put("wolf_armor#main", "equipment/wolf_body/armadillo_scute_overlay", dyed);
                }
                // `Crackiness.WOLF_ARMOR`.
                let left = 1.0 - m.gear.worn as f32 / 64.0;
                if left < 0.95 {
                    put("wolf_armor#main", if left < 0.32 { "wolf/wolf_armor_crackiness_high" } else if left < 0.69 { "wolf/wolf_armor_crackiness_medium" } else { "wolf/wolf_armor_crackiness_low" }, white);
                }
            }
            _ => {}
        }
    }
    if m.wears.iter().any(|w| !w.empty()) {
        let on = match m.species {
            S::ZombieVillager => "zombie_villager",
            S::Drowned => "drowned",
            S::Skeleton | S::Stray | S::Bogged | S::Parched => "skeleton",
            _ => "zombie",
        };
        mail(on, m.wears.each_ref().map(made_of), m.baby() && on == "zombie", &mut put);
    }
}
/// What a piece of armour is made of: 1 and its place in [`MAILS`].
pub fn made_of(s: &Stack) -> u8 {
    let made = if s.empty() { "" } else { s.name().rsplit_once('_').map_or("", |n| n.0) };
    let made = match made { "golden" => "gold", "turtle" => "turtle_scute", m => m };
    MAILS.iter().position(|m| *m == made).map_or(0, |m| m as u8 + 1)
}
/// People's armour, piece by piece: 1 and its place in [`MAILS`].
pub fn mail(on: &str, wears: [u8; 4], small: bool, put: &mut dyn FnMut(&str, &str, Vec3)) {
    for (i, w) in wears.into_iter().enumerate().filter(|w| w.1 > 0) {
        let of = MAILS[(w as usize - 1).min(MAILS.len() - 1)];
        let layer = if small { "humanoid_baby" } else if i == 2 { "humanoid_leggings" } else { "humanoid" };
        let model = format!("{on}{}#{}", if small { "_baby" } else { "" }, PIECES[i]);
        put(&model, &format!("equipment/{layer}/{of}"), if of == "leather" { [0.627, 0.396, 0.251] } else { [1.0; 3] });
        if of == "leather" {
            put(&model, &format!("equipment/{layer}/leather_overlay"), [1.0; 3]);
        }
    }
}
fn join_static(s: Species) -> &'static str {
    if s == Species::Villager { "villager/villager" } else { "zombie_villager/zombie_villager" }
}

/// The woods boats are made of, and what armour for people and for horses is made of, as the game's pictures are named.
pub const WOODS: [&str; 11] = ["oak", "spruce", "birch", "jungle", "acacia", "cherry", "dark_oak", "pale_oak", "mangrove", "bamboo", "poplar"];
pub const MAILS: [&str; 8] = ["leather", "chainmail", "iron", "gold", "diamond", "netherite", "turtle_scute", "copper"];
pub const BARDINGS: [&str; 6] = ["leather", "iron", "gold", "diamond", "netherite", "copper"];
/// Those among the dead that may come in armour, by the model it is laid on.
pub const CLAD: [&str; 6] = ["armor_stand", "zombie", "skeleton", "zombie_villager", "drowned", "player"];
const PIECES: [&str; 4] = ["helmet", "chestplate", "leggings", "boots"];

/// All of the models with their skins, for the converter: what is not here is not in the pack.
pub fn wardrobe() -> Vec<(String, Vec<String>)> {
    let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut all: Vec<(String, Vec<String>)> = WARDROBE.iter().map(|(m, s)| (m.to_string(), own(s))).collect();
    for w in WOODS {
        all.push((format!("boat/{w}#main"), vec![format!("boat/{w}")]));
        all.push((format!("chest_boat/{w}#main"), vec![format!("chest_boat/{w}")]));
    }
    all.push(("cushion#main".into(), COLORS.iter().map(|c| format!("cushion/{c}_cushion")).collect()));
    for who in CLAD {
        for (i, p) in PIECES.iter().enumerate() {
            let layer = if i == 2 { "humanoid_leggings" } else { "humanoid" };
            let mut skins: Vec<String> = MAILS.iter().filter(|m| **m != "turtle_scute" || i == 0).map(|m| format!("equipment/{layer}/{m}")).collect();
            skins.push(format!("equipment/{layer}/leather_overlay"));
            all.push((format!("{who}#{p}"), skins));
        }
    }
    for p in PIECES {
        let mut skins: Vec<String> = MAILS.iter().map(|m| format!("equipment/humanoid_baby/{m}")).collect();
        skins.push("equipment/humanoid_baby/leather_overlay".into());
        all.push((format!("zombie_baby#{p}"), skins));
    }
    let mut barding: Vec<String> = BARDINGS.iter().map(|m| format!("equipment/horse_body/{m}")).collect();
    barding.push("equipment/horse_body/leather_overlay".into());
    all.push(("horse_armor#main".into(), barding.clone()));
    all.push(("undead_horse_armor#main".into(), barding));
    all.push(("nautilus_armor#main".into(), ["iron", "gold", "diamond", "netherite", "copper"].map(|m| format!("equipment/nautilus_body/{m}")).to_vec()));
    let mut rugs: Vec<String> = COLORS.iter().map(|c| format!("equipment/llama_body/{c}")).collect();
    rugs.push("equipment/llama_body/trader_llama".into());
    all.push(("llama#decor".into(), rugs));
    all
}
/// The rest of them.
#[rustfmt::skip]
pub const WARDROBE: &[(&str, &[&str])] = &[
    ("player#main", &["player/wide/steve"]),
    ("pig#main", &["pig/pig_temperate", "pig/pig_warm"]),
    ("cold_pig#main", &["pig/pig_cold"]),
    ("pig_baby#main", &["pig/pig_temperate_baby", "pig/pig_warm_baby", "pig/pig_cold_baby"]),
    ("cow#main", &["cow/cow_temperate"]),
    ("cow_baby#main", &["cow/cow_temperate_baby"]),
    ("warm_cow#main", &["cow/cow_warm"]),
    ("warm_cow_baby#main", &["cow/cow_warm_baby"]),
    ("cold_cow#main", &["cow/cow_cold"]),
    ("cold_cow_baby#main", &["cow/cow_cold_baby"]),
    ("mooshroom#main", &["cow/mooshroom_red", "cow/mooshroom_brown"]),
    ("mooshroom_baby#main", &["cow/mooshroom_red_baby", "cow/mooshroom_brown_baby"]),
    ("sheep#main", &["sheep/sheep"]),
    ("sheep#wool", &["sheep/sheep_wool"]),
    ("sheep#wool_undercoat", &["sheep/sheep_wool_undercoat"]),
    ("sheep_baby#main", &["sheep/sheep_baby"]),
    ("sheep_baby#wool", &["sheep/sheep_wool_baby"]),
    ("chicken#main", &["chicken/chicken_temperate", "chicken/chicken_warm"]),
    ("cold_chicken#main", &["chicken/chicken_cold"]),
    ("chicken_baby#main", &["chicken/chicken_temperate_baby", "chicken/chicken_warm_baby", "chicken/chicken_cold_baby"]),
    ("rabbit#main", &["rabbit/rabbit_brown", "rabbit/rabbit_white", "rabbit/rabbit_black", "rabbit/rabbit_white_splotched", "rabbit/rabbit_gold", "rabbit/rabbit_salt"]),
    ("rabbit_baby#main", &["rabbit/rabbit_brown_baby", "rabbit/rabbit_white_baby", "rabbit/rabbit_black_baby", "rabbit/rabbit_white_splotched_baby", "rabbit/rabbit_gold_baby", "rabbit/rabbit_salt_baby"]),
    ("horse#main", &["horse/horse_white", "horse/horse_creamy", "horse/horse_chestnut", "horse/horse_brown", "horse/horse_black", "horse/horse_gray", "horse/horse_darkbrown", "horse/horse_markings_white", "horse/horse_markings_whitefield", "horse/horse_markings_whitedots", "horse/horse_markings_blackdots"]),
    ("horse_baby#main", &["horse/horse_white_baby", "horse/horse_creamy_baby", "horse/horse_chestnut_baby", "horse/horse_brown_baby", "horse/horse_black_baby", "horse/horse_gray_baby", "horse/horse_darkbrown_baby", "horse/horse_markings_white_baby", "horse/horse_markings_whitefield_baby", "horse/horse_markings_whitedots_baby", "horse/horse_markings_blackdots_baby"]),
    ("donkey#main", &["horse/donkey"]),
    ("donkey_baby#main", &["horse/donkey_baby"]),
    ("mule#main", &["horse/mule"]),
    ("mule_baby#main", &["horse/mule_baby"]),
    ("skeleton_horse#main", &["horse/horse_skeleton"]),
    ("skeleton_horse_baby#main", &["horse/horse_skeleton_baby"]),
    ("zombie_horse#main", &["horse/horse_zombie"]),
    ("zombie_horse_baby#main", &["horse/horse_zombie_baby"]),
    ("llama#main", &["llama/llama_creamy", "llama/llama_white", "llama/llama_brown", "llama/llama_gray"]),
    ("llama_baby#main", &["llama/llama_creamy_baby", "llama/llama_white_baby", "llama/llama_brown_baby", "llama/llama_gray_baby"]),
    ("llama_baby#decor", &["equipment/llama_body/trader_llama_baby"]),
    ("goat#main", &["goat/goat"]),
    ("goat_baby#main", &["goat/goat_baby"]),
    ("panda#main", &["panda/panda", "panda/panda_lazy", "panda/panda_worried", "panda/panda_playful", "panda/panda_brown", "panda/panda_weak", "panda/panda_aggressive"]),
    ("panda_baby#main", &["panda/panda_baby", "panda/lazy_panda_baby", "panda/worried_panda_baby", "panda/playful_panda_baby", "panda/brown_panda_baby", "panda/weak_panda_baby", "panda/aggressive_panda_baby"]),
    ("polar_bear#main", &["bear/polarbear"]),
    ("polar_bear_baby#main", &["bear/polarbear_baby"]),
    ("fox#main", &["fox/fox", "fox/fox_snow", "fox/fox_sleep", "fox/fox_snow_sleep"]),
    ("fox_baby#main", &["fox/fox_baby", "fox/fox_snow_baby", "fox/fox_sleep_baby", "fox/fox_snow_sleep_baby"]),
    ("wolf#main", &["wolf/wolf", "wolf/wolf_tame", "wolf/wolf_angry", "wolf/wolf_woods", "wolf/wolf_woods_tame", "wolf/wolf_woods_angry", "wolf/wolf_ashen", "wolf/wolf_ashen_tame", "wolf/wolf_ashen_angry", "wolf/wolf_black", "wolf/wolf_black_tame", "wolf/wolf_black_angry", "wolf/wolf_chestnut", "wolf/wolf_chestnut_tame", "wolf/wolf_chestnut_angry", "wolf/wolf_rusty", "wolf/wolf_rusty_tame", "wolf/wolf_rusty_angry", "wolf/wolf_spotted", "wolf/wolf_spotted_tame", "wolf/wolf_spotted_angry", "wolf/wolf_striped", "wolf/wolf_striped_tame", "wolf/wolf_striped_angry", "wolf/wolf_snowy", "wolf/wolf_snowy_tame", "wolf/wolf_snowy_angry", "wolf/wolf_collar"]),
    ("wolf_baby#main", &["wolf/wolf_baby", "wolf/wolf_tame_baby", "wolf/wolf_angry_baby", "wolf/wolf_woods_baby", "wolf/wolf_woods_tame_baby", "wolf/wolf_woods_angry_baby", "wolf/wolf_ashen_baby", "wolf/wolf_ashen_tame_baby", "wolf/wolf_ashen_angry_baby", "wolf/wolf_black_baby", "wolf/wolf_black_tame_baby", "wolf/wolf_black_angry_baby", "wolf/wolf_chestnut_baby", "wolf/wolf_chestnut_tame_baby", "wolf/wolf_chestnut_angry_baby", "wolf/wolf_rusty_baby", "wolf/wolf_rusty_tame_baby", "wolf/wolf_rusty_angry_baby", "wolf/wolf_spotted_baby", "wolf/wolf_spotted_tame_baby", "wolf/wolf_spotted_angry_baby", "wolf/wolf_striped_baby", "wolf/wolf_striped_tame_baby", "wolf/wolf_striped_angry_baby", "wolf/wolf_snowy_baby", "wolf/wolf_snowy_tame_baby", "wolf/wolf_snowy_angry_baby", "wolf/wolf_collar_baby"]),
    ("cat#main", &["cat/cat_tabby", "cat/cat_black", "cat/cat_red", "cat/cat_siamese", "cat/cat_british_shorthair", "cat/cat_calico", "cat/cat_persian", "cat/cat_ragdoll", "cat/cat_white", "cat/cat_jellie", "cat/cat_all_black"]),
    ("cat_baby#main", &["cat/cat_tabby_baby", "cat/cat_black_baby", "cat/cat_red_baby", "cat/cat_siamese_baby", "cat/cat_british_shorthair_baby", "cat/cat_calico_baby", "cat/cat_persian_baby", "cat/cat_ragdoll_baby", "cat/cat_white_baby", "cat/cat_jellie_baby", "cat/cat_all_black_baby"]),
    ("cat#collar", &["cat/cat_collar"]),
    ("cat_baby#collar", &["cat/cat_collar_baby"]),
    ("ocelot#main", &["cat/ocelot"]),
    ("ocelot_baby#main", &["cat/ocelot_baby"]),
    ("parrot#main", &["parrot/parrot_red_blue", "parrot/parrot_blue", "parrot/parrot_green", "parrot/parrot_yellow_blue", "parrot/parrot_grey"]),
    ("bee#main", &["bee/bee", "bee/bee_angry", "bee/bee_nectar", "bee/bee_angry_nectar"]),
    ("bee_baby#main", &["bee/bee_baby", "bee/bee_angry_baby", "bee/bee_nectar_baby", "bee/bee_angry_nectar_baby"]),
    ("turtle#main", &["turtle/turtle"]),
    ("turtle_baby#main", &["turtle/turtle_baby"]),
    ("armadillo#main", &["armadillo/armadillo"]),
    ("armadillo_baby#main", &["armadillo/armadillo_baby"]),
    ("camel#main", &["camel/camel"]),
    ("camel_baby#main", &["camel/camel_baby"]),
    ("frog#main", &["frog/frog_temperate", "frog/frog_warm", "frog/frog_cold"]),
    ("tadpole#main", &["tadpole/tadpole"]),
    ("axolotl#main", &["axolotl/axolotl_lucy", "axolotl/axolotl_wild", "axolotl/axolotl_gold", "axolotl/axolotl_cyan", "axolotl/axolotl_blue"]),
    ("axolotl_baby#main", &["axolotl/axolotl_lucy_baby", "axolotl/axolotl_wild_baby", "axolotl/axolotl_gold_baby", "axolotl/axolotl_cyan_baby", "axolotl/axolotl_blue_baby"]),
    ("squid#main", &["squid/squid"]),
    ("squid_baby#main", &["squid/squid_baby"]),
    ("glow_squid#main", &["squid/glow_squid"]),
    ("glow_squid_baby#main", &["squid/glow_squid_baby"]),
    ("cod#main", &["fish/cod"]),
    ("salmon#main", &["fish/salmon"]),
    ("salmon_small#main", &["fish/salmon"]),
    ("salmon_large#main", &["fish/salmon"]),
    ("tropical_fish_small#main", &["fish/tropical_a"]),
    ("tropical_fish_large#main", &["fish/tropical_b"]),
    ("tropical_fish_small#pattern", &["fish/tropical_a_pattern_1", "fish/tropical_a_pattern_2", "fish/tropical_a_pattern_3", "fish/tropical_a_pattern_4", "fish/tropical_a_pattern_5", "fish/tropical_a_pattern_6"]),
    ("tropical_fish_large#pattern", &["fish/tropical_b_pattern_1", "fish/tropical_b_pattern_2", "fish/tropical_b_pattern_3", "fish/tropical_b_pattern_4", "fish/tropical_b_pattern_5", "fish/tropical_b_pattern_6"]),
    ("pufferfish_small#main", &["fish/pufferfish"]),
    ("pufferfish_medium#main", &["fish/pufferfish"]),
    ("pufferfish_big#main", &["fish/pufferfish"]),
    ("dolphin#main", &["dolphin/dolphin"]),
    ("dolphin_baby#main", &["dolphin/dolphin_baby"]),
    ("nautilus#main", &["nautilus/nautilus"]),
    ("nautilus_baby#main", &["nautilus/nautilus_baby"]),
    ("zombie_nautilus#main", &["nautilus/zombie_nautilus"]),
    ("zombie_nautilus_coral#main", &["nautilus/zombie_nautilus_coral"]),
    ("bat#main", &["bat/bat"]),
    ("allay#main", &["allay/allay"]),
    ("villager#main", &["villager/villager", "villager/profession_level/stone", "villager/profession_level/iron", "villager/profession_level/gold", "villager/profession_level/emerald", "villager/profession_level/diamond", "villager/type/plains", "villager/type/desert", "villager/type/jungle", "villager/type/savanna", "villager/type/snow", "villager/type/swamp", "villager/type/taiga", "villager/profession/armorer", "villager/profession/butcher", "villager/profession/cartographer", "villager/profession/cleric", "villager/profession/farmer", "villager/profession/fisherman", "villager/profession/fletcher", "villager/profession/leatherworker", "villager/profession/librarian", "villager/profession/mason", "villager/profession/nitwit", "villager/profession/shepherd", "villager/profession/toolsmith", "villager/profession/weaponsmith"]),
    ("villager_no_hat#main", &["villager/type/plains", "villager/type/desert", "villager/type/jungle", "villager/type/savanna", "villager/type/snow", "villager/type/swamp", "villager/type/taiga"]),
    ("villager_baby#main", &["villager/villager_baby", "villager/baby/plains", "villager/baby/desert", "villager/baby/jungle", "villager/baby/savanna", "villager/baby/snow", "villager/baby/swamp", "villager/baby/taiga"]),
    ("zombie_villager#main", &["zombie_villager/zombie_villager", "zombie_villager/type/plains", "zombie_villager/type/desert", "zombie_villager/type/jungle", "zombie_villager/type/savanna", "zombie_villager/type/snow", "zombie_villager/type/swamp", "zombie_villager/type/taiga", "zombie_villager/profession/armorer", "zombie_villager/profession/butcher", "zombie_villager/profession/cartographer", "zombie_villager/profession/cleric", "zombie_villager/profession/farmer", "zombie_villager/profession/fisherman", "zombie_villager/profession/fletcher", "zombie_villager/profession/leatherworker", "zombie_villager/profession/librarian", "zombie_villager/profession/mason", "zombie_villager/profession/nitwit", "zombie_villager/profession/shepherd", "zombie_villager/profession/toolsmith", "zombie_villager/profession/weaponsmith"]),
    ("zombie_villager_no_hat#main", &["zombie_villager/type/plains", "zombie_villager/type/desert", "zombie_villager/type/jungle", "zombie_villager/type/savanna", "zombie_villager/type/snow", "zombie_villager/type/swamp", "zombie_villager/type/taiga"]),
    ("zombie_villager_baby#main", &["zombie_villager/zombie_villager_baby", "zombie_villager/baby/plains", "zombie_villager/baby/desert", "zombie_villager/baby/jungle", "zombie_villager/baby/savanna", "zombie_villager/baby/snow", "zombie_villager/baby/swamp", "zombie_villager/baby/taiga"]),
    ("wandering_trader#main", &["wandering_trader/wandering_trader"]),
    ("iron_golem#main", &["iron_golem/iron_golem", "iron_golem/iron_golem_crackiness_low", "iron_golem/iron_golem_crackiness_medium", "iron_golem/iron_golem_crackiness_high"]),
    ("zombie#main", &["zombie/zombie"]),
    ("zombie_baby#main", &["zombie/zombie_baby"]),
    ("husk#main", &["zombie/husk"]),
    ("husk_baby#main", &["zombie/husk_baby"]),
    ("drowned#main", &["zombie/drowned"]),
    ("drowned_baby#main", &["zombie/drowned_baby"]),
    ("frostbite#main", &["zombie/frostbite"]),
    ("frostbite_baby#main", &["zombie/frostbite_baby"]),
    ("drowned#outer", &["zombie/drowned_outer_layer"]),
    ("drowned_baby#outer", &["zombie/drowned_outer_layer_baby"]),
    ("frostbite#outer", &["zombie/frostbite_outer_layer"]),
    ("skeleton#main", &["skeleton/skeleton"]),
    ("stray#main", &["skeleton/stray"]),
    ("bogged#main", &["skeleton/bogged"]),
    ("parched#main", &["skeleton/parched"]),
    ("stray#outer", &["skeleton/stray_overlay"]),
    ("bogged#outer", &["skeleton/bogged_overlay"]),
    ("creeper#main", &["creeper/creeper"]),
    ("spider#main", &["spider/spider", "spider/spider_eyes"]),
    ("cave_spider#main", &["spider/cave_spider", "spider/spider_eyes"]),
    ("enderman#main", &["enderman/enderman", "enderman/enderman_eyes"]),
    ("silverfish#main", &["silverfish/silverfish"]),
    ("slime#main", &["slime/slime"]),
    ("slime#outer", &["slime/slime"]),
    ("sulfur_cube#main", &["sulfur_cube/sulfur_cube_outer"]),
    ("sulfur_cube#inner", &["sulfur_cube/sulfur_cube_inner"]),
    ("sulfur_cube_small#main", &["sulfur_cube/sulfur_cube_outer_small"]),
    ("sulfur_cube_small#inner", &["sulfur_cube/sulfur_cube_inner_small"]),
    ("witch#main", &["witch/witch"]),
    ("phantom#main", &["phantom/phantom", "phantom/phantom_eyes"]),
    ("guardian#main", &["guardian/guardian"]),
    ("elder_guardian#main", &["guardian/guardian_elder"]),
    ("pillager#main", &["illager/pillager"]),
    ("vindicator#main", &["illager/vindicator"]),
    ("evoker#main", &["illager/evoker"]),
    ("ravager#main", &["illager/ravager"]),
    ("vex#main", &["illager/vex", "illager/vex_charging"]),
    ("minecart#main", &["minecart/minecart"]),
    ("end_crystal#main", &["end_crystal/end_crystal"]),
    ("armor_stand#main", &["armorstand/armorstand"]),
    ("horse#saddle", &["equipment/horse_saddle/saddle"]),
    ("donkey#saddle", &["equipment/donkey_saddle/saddle"]),
    ("mule#saddle", &["equipment/mule_saddle/saddle"]),
    ("skeleton_horse#saddle", &["equipment/skeleton_horse_saddle/saddle"]),
    ("zombie_horse#saddle", &["equipment/zombie_horse_saddle/saddle"]),
    ("pig#saddle", &["equipment/pig_saddle/saddle"]),
    ("camel#saddle", &["equipment/camel_saddle/saddle"]),
    ("nautilus#saddle", &["equipment/nautilus_saddle/saddle"]),
    ("wolf_armor#main", &["equipment/wolf_body/armadillo_scute", "equipment/wolf_body/armadillo_scute_overlay", "wolf/wolf_armor_crackiness_low", "wolf/wolf_armor_crackiness_medium", "wolf/wolf_armor_crackiness_high"]),
    ("leash_knot#main", &["lead_knot/lead_knot"]),
    ("trident#main", &["trident/trident"]),
    ("shield#main", &["shield/shield_base", "shield/shield_base_nopattern"]),
    ("elytra#main", &["equipment/wings/elytra"]),
    ("book#main", &["enchantment/enchanting_table_book"]),
    ("creeper#armor", &["creeper/creeper_armor"]),
    ("evoker_fangs#main", &["illager/evoker_fangs"]),
    ("llama_spit#main", &["llama/llama_spit"]),
    ("warden#main", &["warden/warden"]),
    ("warden#bioluminescent", &["warden/warden_bioluminescent_layer"]),
    ("warden#pulsating_spots", &["warden/warden_pulsating_spots_1", "warden/warden_pulsating_spots_2"]),
    ("warden#tendrils", &["warden/warden"]),
    ("warden#heart", &["warden/warden_heart"]),
    ("breeze#main", &["breeze/breeze"]),
    ("breeze#wind", &["breeze/breeze_wind"]),
    ("breeze#eyes", &["breeze/breeze_eyes"]),
    ("wind_charge#main", &["projectiles/wind_charge"]),
    ("creaking#main", &["creaking/creaking"]),
    ("creaking#eyes", &["creaking/creaking_eyes"]),
];

#[cfg(test)]
mod tests {
    use super::*;
    /// Whatever a mob may come as, its clothes are in the wardrobe.
    #[test]
    fn everything_worn_is_in_the_wardrobe() {
        let mut out = Vec::new();
        let all = wardrobe();
        for s in Species::ALL {
            let mut m = Mob::new(1, s, [0.0; 3], 0.0, 1);
            for look in 0..16 * 32 * 2 {
                (m.look, m.second, m.color, m.size) = ((look % 16) as u8, (look % 15) as u8, (look % 16) as u8, look % 3);
                m.growth = if look & 512 != 0 { -1 } else { 0 };
                m.flags = look as u64 / 16 % 32 * 7;
                m.health = (look % 100) as f32;
                dress(&m, &mut out);
            }
            assert!(!out.is_empty());
            for d in out.drain(..) {
                let model = all.iter().find(|w| key(&w.0) == d.model).unwrap_or_else(|| panic!("{s:?} wears a model that is not there"));
                assert!(model.1.iter().any(|k| key(k) == d.skin), "{s:?} wears a skin {} has not", model.0);
            }
        }
    }
    #[test]
    fn no_two_names_share_a_key() {
        let w = wardrobe();
        let mut all: Vec<&str> = w.iter().flat_map(|w| w.1.iter().map(String::as_str).chain([w.0.as_str()])).collect();
        all.sort();
        all.dedup();
        let mut keys: Vec<u32> = all.iter().map(|n| key(n)).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all.len());
    }
}
