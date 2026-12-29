//! Villagers, after `VillagerGoalPackages`: they work, meet, play and sleep by the time of day.
use super::own::middle;
use super::*;

/// What a villager may have a use for, `PoiTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// The head of a bed.
    Bed,
    Bell,
    /// Where a trade is done, by its number in `looks::TRADES`.
    Job(u8),
}
impl Site {
    /// What a block is to them, by its whole name.
    pub fn of(name: &str) -> Option<Self> {
        let block = name.split('[').next().unwrap_or("");
        if block.ends_with("_bed") {
            return name.contains("part=head").then_some(Self::Bed);
        }
        if block == "bell" {
            return Some(Self::Bell);
        }
        (1..crate::looks::TRADES.len() as u8).find(|&t| t != NITWIT && workplace(t).0.split('|').any(|b| b == block)).map(Self::Job)
    }
}
pub(super) const NITWIT: u8 = 11;
/// What each trade works at, and how that sounds.
pub(super) fn workplace(trade: u8) -> (&'static str, &'static str) {
    match crate::looks::TRADES[trade as usize % crate::looks::TRADES.len()] {
        "armorer" => ("blast_furnace", "entity.villager.work_armorer"),
        "butcher" => ("smoker", "entity.villager.work_butcher"),
        "cartographer" => ("cartography_table", "entity.villager.work_cartographer"),
        "cleric" => ("brewing_stand", "entity.villager.work_cleric"),
        "farmer" => ("composter", "entity.villager.work_farmer"),
        "fisherman" => ("barrel", "entity.villager.work_fisherman"),
        "fletcher" => ("fletching_table", "entity.villager.work_fletcher"),
        "leatherworker" => ("cauldron|water_cauldron|lava_cauldron|powder_snow_cauldron", "entity.villager.work_leatherworker"),
        "librarian" => ("lectern", "entity.villager.work_librarian"),
        "mason" => ("stonecutter", "entity.villager.work_mason"),
        "shepherd" => ("loom", "entity.villager.work_shepherd"),
        "toolsmith" => ("smithing_table", "entity.villager.work_toolsmith"),
        "weaponsmith" => ("grindstone", "entity.villager.work_weaponsmith"),
        _ => ("", ""),
    }
}
pub(super) fn farmer(m: &Mob) -> bool {
    crate::looks::TRADES[m.second as usize % crate::looks::TRADES.len()] == "farmer"
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hour {
    Idle,
    Work,
    Meet,
    Play,
    Rest,
}
/// `timeline/villager_schedule`.
pub(super) fn hour(m: &Mob, cx: &Cx) -> Hour {
    match (m.baby(), cx.time) {
        (_, 0..10 | 12000..) => Hour::Rest,
        (true, 3000..6000 | 10000..) => Hour::Play,
        (false, 2000..9000) => Hour::Work,
        (false, 9000..11000) => Hour::Meet,
        _ => Hour::Idle,
    }
}
pub(super) fn manhattan(m: &Mob, p: [i32; 3]) -> i32 {
    (0..3).map(|i| (m.at[i].floor() as i32 - p[i]).abs()).sum()
}
/// `VillagerHostilesSensor`: the nearest of those it fears, each from its own distance.
pub(super) fn hostile(m: &Mob, cx: &Cx) -> Option<[f64; 3]> {
    use Species as S;
    let eye = m.eye();
    cx.nearest(m, 15.0, |o| {
        let far = match o.species {
            S::Zombie | S::Husk | S::Drowned | S::Frostbite | S::ZombieVillager | S::Vex => 8.0,
            S::Vindicator => 10.0,
            S::Evoker | S::Ravager => 12.0,
            S::Pillager => 15.0,
            _ => return false,
        };
        distance2(o.at, m.at) <= far * far && crate::blocks::clear(cx.w, eye, [o.at[0], o.at[1] + o.eye as f64, o.at[2]])
    })
    .map(|o| o.at)
}
/// `Villager.spawnGolemIfNeeded`.
pub(super) fn golem(m: &mut Mob, cx: &mut Cx, agree: usize) {
    if !m.wants_golem() {
        return;
    }
    let near = |o: &&Seen| (0..3).all(|i| (o.at[i] - m.at[i]).abs() < if i == 1 { 11.0 } else { 10.6 });
    if 1 + cx.others.iter().filter(|o| o.id != m.id && o.species == Species::Villager && o.wants_golem).filter(near).take(4).count() < agree {
        return;
    }
    let p = m.at.map(|v| v.floor() as i32);
    for _ in 0..10 {
        let (x, z) = (p[0] + m.random.int(17) - 8, p[2] + m.random.int(17) - 8);
        let found = (p[1] - 6..=p[1] + 6).rev().find(|&y| cx.w.info(x, y - 1, z).is_some_and(|i| i.solid()) && super::super::ways::room(cx.w, Species::IronGolem, 1.0, [x, y, z]));
        if let Some(y) = found {
            cx.events.push(Event::Birth { species: Species::IronGolem, at: middle([x, y, z]), size: 1, look: 0, baby: false, by: m.id });
            m.count[7] = m.age + 599;
            return;
        }
    }
}

/// `Some(None)` for air, `Some(Some(age, most))` for a crop, `None` for anything else.
#[allow(clippy::option_option)]
pub(super) fn crop(cx: &Cx, p: [i32; 3]) -> Option<Option<(i32, i32)>> {
    let id = cx.w.block(p[0], p[1], p[2])?;
    if id == 0 {
        return Some(None);
    }
    let most = match cx.block(p) {
        "wheat" | "carrots" | "potatoes" => 7,
        "beetroots" => 3,
        _ => return None,
    };
    Some(Some((cx.w.blocks().property(id, "age")?.parse().ok()?, most)))
}
/// `WorkAtComposter`: bread of its wheat, and its seeds into the composter, which gives bone meal.
pub(super) fn compost(m: &mut Mob, cx: &mut Cx, p: [i32; 3]) {
    let bread = (m.count[4] / 3).min(3);
    m.count[4] -= bread * 3;
    m.count[0] += bread * 4;
    let Some(id) = cx.w.block(p[0], p[1], p[2]) else { return };
    let Some(old) = cx.w.blocks().property(id, "level").and_then(|l| l.parse::<i32>().ok()) else { return };
    let mut level = old;
    if level == 8 {
        level = 0;
        m.count[1] += 1;
        m.say("block.composter.empty", cx.events);
    }
    // Ten seeds it keeps.
    let mut left = (m.count[6] - 10).clamp(0, 20);
    while left > 0 && level < 7 {
        (left, m.count[6]) = (left - 1, m.count[6] - 1);
        if level == 0 || m.random.float() < 0.3 {
            level += 1;
        }
    }
    if level != old {
        cx.events.push(Event::Put { at: p, name: format!("composter[level={}]", if level == 7 { 8 } else { level }), loud: false });
        cx.events.push(Event::Dust { dust: Bit::Happy, at: [p[0] as f64 + 0.5, p[1] as f64 + 1.0, p[2] as f64 + 0.5], spread: 0.3, count: 5 });
        m.say("block.composter.fill_success", cx.events);
    }
}

/// The places in use that make a village (`PoiManager`, `IS_OCCUPIED`): beds and workplaces of somebody's, and bells.
pub(super) fn used<'a>(cx: &'a Cx) -> impl Iterator<Item = [i32; 3]> + 'a {
    let people = cx.others.iter().filter(|o| o.species == Species::Villager);
    people.flat_map(|o| [o.home, o.mark].into_iter().flatten()).chain(cx.sites.iter().filter(|s| s.1 == Site::Bell).map(|s| s.0))
}
/// `ServerLevel.sectionsToVillage`: how many sections of 16 lie between a place and the next of those, 7 at most.
pub(super) fn sections(cx: &Cx, p: [i32; 3]) -> i32 {
    used(cx).map(|q| (0..3).map(|i| ((q[i] >> 4) - (p[i] >> 4)).abs()).max().unwrap_or(0)).min().unwrap_or(7).min(7)
}
/// `ServerLevel.isVillage`.
pub(super) fn is_village(cx: &Cx, at: [f64; 3]) -> bool {
    sections(cx, at.map(|v| v.floor() as i32)) <= 1
}
