//! How blocks are put down, how they join their neighbours, and what they need to stay where they are.
use crate::DIRS;
use crate::blocks::{Blocks, Hit, Info, Kind, Tool, World};

type At = [i32; 3];
pub fn beside(p: At, d: usize) -> At {
    [p[0] + DIRS[d][0], p[1] + DIRS[d][1], p[2] + DIRS[d][2]]
}
const NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
/// A side's place in [`DIRS`].
pub fn side(name: &str) -> Option<usize> {
    NAMES.iter().position(|n| *n == name)
}
/// The side someone faces who looks along `yaw` (radians).
pub fn ahead(yaw: f32) -> usize {
    let quarter = (yaw.rem_euclid(std::f32::consts::TAU) / std::f32::consts::FRAC_PI_2).round() as usize % 4;
    [3, 4, 2, 5][quarter]
}
/// A side turned a quarter to the right, seen from above.
fn right(d: usize) -> usize {
    [0, 1, 5, 4, 2, 3][d]
}
fn left(d: usize) -> usize {
    right(d) ^ 1
}
fn at(w: &dyn World, p: At) -> Option<(u16, &Info)> {
    let id = w.block(p[0], p[1], p[2])?;
    Some((id, w.blocks().get(id)))
}
fn facing(b: &Blocks, id: u16) -> Option<usize> {
    b.property(id, "facing").and_then(side)
}

/// What an item that is no block plants or puts down.
pub fn plants(item: &str) -> Option<&'static str> {
    Some(match item {
        "wheat_seeds" => "wheat[age=0]",
        "carrot" => "carrots[age=0]",
        "potato" => "potatoes[age=0]",
        "beetroot_seeds" => "beetroots[age=0]",
        "melon_seeds" => "melon_stem[age=0]",
        "pumpkin_seeds" => "pumpkin_stem[age=0]",
        "sweet_berries" => "sweet_berry_bush[age=0]",
        _ => return None,
    })
}

/// The blocks that come of putting `item` where the pointer is: mostly one, two for doors, beds and tall plants.
/// `None` when it cannot be put there. Someone standing in the way is not looked at.
pub fn place(w: &dyn World, item: u16, h: &Hit, yaw: f32, sneaks: bool) -> Option<Vec<(At, u16)>> {
    let b = w.blocks();
    let me = b.get(item);
    let up = (h.point[1] - h.at[1] as f64) as f32;
    let (here, clicked) = at(w, h.at)?;
    let ahead = ahead(yaw);
    if me.kind == Kind::Slab {
        // Onto its other half.
        let lower = |id| b.property(id, "type") == Some("bottom");
        if clicked.block == me.block && b.property(here, "type") != Some("double") && (h.face == 1 && lower(here) || h.face == 0 && !lower(here)) {
            return b.alter(item, &[("type", "double")]).map(|d| vec![(h.at, d)]);
        }
    }
    let p = if clicked.gives_way { h.at } else { beside(h.at, h.face) };
    let (old, there) = at(w, p)?;
    let (lo, hi) = w.heights();
    let high = h.face == 0 || h.face != 1 && up > 0.5;
    if me.kind == Kind::Slab && there.block == me.block && b.property(old, "type") != Some("double") {
        return b.alter(item, &[("type", "double")]).map(|d| vec![(p, d)]);
    }
    let free = |p: At| (lo..hi).contains(&p[1]) && at(w, p).is_some_and(|i| i.1.gives_way);
    if !free(p) {
        return None;
    }
    let one = |id: Option<u16>| id.map(|id| vec![(p, id)]);
    let made = match me.kind {
        Kind::Torch => {
            let wall = (h.face > 1 && !clicked.gives_way).then(|| b.state(&format!("{}[facing={}]", me.block.replace("torch", "wall_torch"), NAMES[h.face]))).flatten();
            one(wall.filter(|&t| stands(w, p, t)).or(Some(item)))
        }
        Kind::Ladder => one(b.alter(item, &[("facing", NAMES[if h.face > 1 { h.face } else { ahead ^ 1 }])])),
        Kind::Lantern => one(b.alter(item, &[("hanging", if h.face == 0 || !at(w, beside(p, 0)).is_some_and(|u| u.1.bears(false)) { "true" } else { "false" })])),
        Kind::Door => {
            let top = beside(p, 1);
            if !free(top) {
                return None;
            }
            // Beside another door it opens the other way; else away from the wall it stands at.
            let solid = |d| [p, top].iter().filter(|&&q| at(w, beside(q, d)).is_some_and(|i| i.1.solid())).count();
            let door = |d| at(w, beside(p, d)).is_some_and(|i| i.1.kind == Kind::Door);
            let (l, r) = (left(ahead), right(ahead));
            let hit = [h.point[0] - p[0] as f64 - 0.5, h.point[2] - p[2] as f64 - 0.5];
            let to_right = hit[0] * DIRS[r][0] as f64 + hit[1] * DIRS[r][2] as f64 > 0.0;
            let hinge = if door(l) && !door(r) || solid(r) > solid(l) { "right" } else if door(r) && !door(l) || solid(l) > solid(r) { "left" } else if to_right { "right" } else { "left" };
            let half = |half| b.alter(item, &[("facing", NAMES[ahead]), ("hinge", hinge), ("half", half), ("open", "false")]);
            Some(vec![(p, half("lower")?), (top, half("upper")?)])
        }
        Kind::Bed => {
            let head = beside(p, ahead);
            if !free(head) {
                return None;
            }
            let part = |part| b.alter(item, &[("facing", NAMES[ahead]), ("part", part)]);
            Some(vec![(p, part("foot")?), (head, part("head")?)])
        }
        Kind::Tall => {
            let top = beside(p, 1);
            if !free(top) {
                return None;
            }
            Some(vec![(p, b.alter(item, &[("half", "lower")])?), (top, b.alter(item, &[("half", "upper")])?)])
        }
        Kind::Trapdoor => one(b.alter(item, &[("facing", NAMES[if h.face > 1 { h.face } else { ahead ^ 1 }]), ("half", if high { "top" } else { "bottom" }), ("open", "false")])),
        Kind::Gate => one(b.alter(item, &[("facing", NAMES[ahead]), ("open", "false")])),
        Kind::Stairs => one(b.alter(item, &[("facing", NAMES[ahead]), ("half", if high { "top" } else { "bottom" })])),
        Kind::Slab => one(b.alter(item, &[("type", if high { "top" } else { "bottom" })])),
        Kind::Chest if me.block != "barrel" => {
            // Beside another that faces the same way and is alone, it becomes that one's other half.
            let f = ahead ^ 1;
            let alone = |d: usize| at(w, beside(p, d)).is_some_and(|(i, n)| n.block == me.block && b.property(i, "type").is_none_or(|t| t == "single") && facing(b, i) == Some(f));
            let half = if sneaks { "single" } else if alone(right(f)) { "left" } else if alone(left(f)) { "right" } else { "single" };
            one(b.alter(item, &[("facing", NAMES[f]), ("type", half)]))
        }
        _ => {
            let mut to = Vec::new();
            if b.property(item, "axis").is_some() {
                to.push(("axis", ["y", "z", "x"][h.face / 2]));
            }
            if b.property(item, "facing").is_some() {
                to.push(("facing", NAMES[ahead ^ 1]));
            }
            one(if to.is_empty() { None } else { b.alter(item, &to) }.or(Some(item)))
        }
    }
    // A world file may lack a state: then what it has must do.
    .unwrap_or_else(|| vec![(p, item)]);
    let (first, id) = made[0];
    let id = join(w, first, id);
    if !stands_apart(w, first, id) {
        return None;
    }
    let mut made = made;
    made[0].1 = id;
    Some(made)
}

fn on_soil(i: &Info) -> bool {
    matches!(i.block.as_str(), "dirt" | "grass_block" | "podzol" | "mycelium" | "coarse_dirt" | "rooted_dirt" | "moss_block" | "pale_moss_block" | "mud" | "muddy_mangrove_roots" | "farmland")
}
/// Whether a block can stay, not looking at the other half of those that have two.
fn stands_apart(w: &dyn World, p: At, id: u16) -> bool {
    let b = w.blocks();
    let i = b.get(id);
    let under = at(w, beside(p, 0)).map(|u| u.1);
    let behind = || facing(b, id).and_then(|f| at(w, beside(p, f ^ 1))).is_some_and(|i| i.1.solid());
    let on = |ok: &dyn Fn(&Info) -> bool| under.is_some_and(ok);
    let half = b.property(id, "half");
    match i.kind {
        _ if !i.rests => true,
        Kind::WallTorch | Kind::Ladder => behind(),
        Kind::Torch => on(&|u| u.bears(false)),
        Kind::Lantern => if b.property(id, "hanging") == Some("true") { at(w, beside(p, 1)).is_some_and(|u| u.1.bears(true)) } else { on(&|u| u.bears(false)) },
        Kind::Door => half == Some("upper") || on(&|u| u.bears(false)),
        Kind::Tall => half == Some("upper") || on(&on_soil),
        Kind::Bed => true,
        Kind::Plant if i.block.contains("dry_grass") || i.block == "dead_bush" => on(&|u| on_soil(u) || u.block.contains("sand") || u.block.contains("terracotta")),
        Kind::Plant | Kind::Sapling | Kind::Berry => on(&on_soil),
        Kind::Crop | Kind::Stem => on(&|u| u.kind == Kind::Farmland),
        Kind::Farmland => at(w, beside(p, 1)).is_none_or(|a| !a.1.solid()),
        Kind::Cane => on(&|u| u.kind == Kind::Cane) || on(&|u| on_soil(u) || matches!(u.block.as_str(), "sand" | "red_sand")) && (2..6).any(|d| at(w, beside(beside(p, 0), d)).is_some_and(|n| n.1.fluid && !n.1.lava)),
        Kind::Cactus => on(&|u| u.kind == Kind::Cactus || matches!(u.block.as_str(), "sand" | "red_sand")) && !(2..6).any(|d| at(w, beside(p, d)).is_some_and(|n| n.1.solid() || n.1.lava)),
        Kind::Carpet | Kind::Cake => on(&|u| !u.boxes.is_empty()),
        _ if i.block == "vine" => hung(w, p, id).is_some(),
        Kind::Fire => (0..6).any(|d| at(w, beside(p, d)).is_some_and(|n| burns(&n.1.block))) || on(&|u| u.solid()),
        _ => on(&|u| u.solid()),
    }
}
/// `VineBlock.getUpdatedState`: a vine with only the sides that still hold on to something, a block or the vine above;
/// `None` when it has none left.
fn hung(w: &dyn World, p: At, id: u16) -> Option<u16> {
    let b = w.blocks();
    let above = at(w, beside(p, 1));
    let holds = |d: usize| at(w, beside(p, d)).is_none_or(|n| n.1.solid());
    let on = |id: u16, d: usize| b.property(id, NAMES[d]) == Some("true");
    let kept = |d: usize| on(id, d) && (holds(d) || d > 1 && above.is_some_and(|(i, n)| n.block == "vine" && on(i, d)));
    let to: Vec<(&str, &str)> = (1..6).map(|d| (NAMES[d], if kept(d) { "true" } else { "false" })).collect();
    to.iter().any(|t| t.1 == "true").then(|| b.alter(id, &to).unwrap_or(id))
}
/// Whether a block can stay where it is.
pub fn stands(w: &dyn World, p: At, id: u16) -> bool {
    stands_apart(w, p, id) && other(w, p, id).is_none_or(|q| at(w, q).is_none_or(|o| o.1.block == w.blocks().get(id).block))
}
/// Where the other half of a door, a bed or a tall plant is.
pub fn other(w: &dyn World, p: At, id: u16) -> Option<At> {
    let b = w.blocks();
    match b.get(id).kind {
        Kind::Door | Kind::Tall => Some(beside(p, (b.property(id, "half") == Some("lower")) as usize)),
        Kind::Bed => {
            let f = facing(b, id)?;
            Some(beside(p, if b.property(id, "part") == Some("foot") { f } else { f ^ 1 }))
        }
        _ => None,
    }
}
/// Whether fire lives on it.
pub fn burns(block: &str) -> bool {
    crate::items::fuel(block) > 0 || block.ends_with("leaves") || matches!(block, "short_grass" | "fern" | "tall_grass" | "hay_block" | "tnt" | "vine" | "dead_bush")
}

/// The state a block takes from its neighbours: fences, panes and walls reach out, stairs turn corners.
pub fn join(w: &dyn World, p: At, id: u16) -> u16 {
    let b = w.blocks();
    let me = b.get(id);
    let flat = |n: &Info| n.solid() && n.kind != Kind::Leaves && !matches!(n.block.as_str(), "pumpkin" | "carved_pumpkin" | "jack_o_lantern" | "melon" | "barrier");
    let gate = |i: u16, d: usize| b.get(i).kind == Kind::Gate && facing(b, i).is_some_and(|f| f / 2 != d / 2);
    let reaches = |d: usize| {
        at(w, beside(p, d)).is_some_and(|(i, n)| match me.kind {
            Kind::Fence(_) => n.kind == me.kind || gate(i, d) || flat(n),
            Kind::Pane => matches!(n.kind, Kind::Pane | Kind::Wall) || flat(n),
            _ => matches!(n.kind, Kind::Pane | Kind::Wall) || gate(i, d) || flat(n),
        })
    };
    let new = match me.kind {
        _ if me.block == "vine" => hung(w, p, id),
        Kind::Fence(_) | Kind::Pane => {
            let to: Vec<(&str, &str)> = (2..6).map(|d| (NAMES[d], if reaches(d) { "true" } else { "false" })).collect();
            b.alter(id, &to)
        }
        Kind::Wall => {
            let on: Vec<bool> = (2..6).map(&reaches).collect();
            // The post shows but in the middle of a straight run with nothing on it.
            let straight = on[0] == on[1] && on[2] == on[3] && on[0] != on[2];
            let post = !straight || at(w, beside(p, 1)).is_some_and(|a| a.0 != 0);
            let mut to: Vec<(&str, &str)> = (0..4).map(|i| (NAMES[i + 2], if on[i] { "low" } else { "none" })).collect();
            to.push(("up", if post { "true" } else { "false" }));
            b.alter(id, &to)
        }
        Kind::Stairs => b.alter(id, &[("shape", corner(w, p, id))]),
        Kind::Chest => {
            // `ChestBlock.updateShape`: it follows a half that has turned to it, and is alone again without one.
            let mine = b.property(id, "type").unwrap_or("single");
            let turned = |d: usize| at(w, beside(p, d)).filter(|n| n.1.block == me.block && facing(b, n.0) == facing(b, id)).and_then(|n| b.property(n.0, "type"));
            facing(b, id).and_then(|f| {
                let to = match mine {
                    "single" if turned(right(f)) == Some("right") => "left",
                    "single" if turned(left(f)) == Some("left") => "right",
                    "left" if turned(right(f)) != Some("right") && turned(right(f)) != Some("single") => "single",
                    "right" if turned(left(f)) != Some("left") && turned(left(f)) != Some("single") => "single",
                    _ => return None,
                };
                b.alter(id, &[("type", to)])
            })
        }
        _ => None,
    };
    new.unwrap_or(id)
}
/// `StairBlock.getStairsShape`.
fn corner(w: &dyn World, p: At, id: u16) -> &'static str {
    let b = w.blocks();
    let half = b.property(id, "half");
    let Some(f) = facing(b, id) else { return "straight" };
    // The way a stair of the same half beside this one faces.
    let stair = |d: usize| at(w, beside(p, d)).filter(|n| n.1.kind == Kind::Stairs && b.property(n.0, "half") == half).and_then(|n| facing(b, n.0));
    // It may turn unless its neighbour runs on.
    let may = |d: usize| stair(d) != Some(f);
    if let Some(o) = stair(f)
        && o / 2 != f / 2
        && may(o ^ 1)
    {
        return if o == left(f) { "outer_left" } else { "outer_right" };
    }
    if let Some(o) = stair(f ^ 1)
        && o / 2 != f / 2
        && may(o)
    {
        return if o == left(f) { "inner_left" } else { "inner_right" };
    }
    "straight"
}

/// A chest's two halves, the one with the upper rows first; the second is `None` for a single one.
pub fn halves(w: &dyn World, p: At, id: u16) -> (At, Option<At>) {
    let b = w.blocks();
    let Some(f) = facing(b, id) else { return (p, None) };
    let (mine, d) = match b.property(id, "type") {
        Some("left") => ("left", right(f)),
        Some("right") => ("right", left(f)),
        _ => return (p, None),
    };
    let q = beside(p, d);
    let theirs = if mine == "left" { "right" } else { "left" };
    let there = at(w, q).is_some_and(|(i, n)| n.block == b.get(id).block && facing(b, i) == Some(f) && b.property(i, "type") == Some(theirs));
    if !there {
        (p, None)
    } else if mine == "right" {
        (p, Some(q))
    } else {
        (q, Some(p))
    }
}

/// What using a tool on a block makes of it: paths, fields, stripped logs.
pub fn worked(b: &Blocks, id: u16, tool: Tool) -> Option<u16> {
    let n = b.get(id).block.as_str();
    match (tool, n) {
        (Tool::Hoe, "dirt" | "grass_block" | "dirt_path") => b.state("farmland[moisture=0]"),
        (Tool::Hoe, "coarse_dirt" | "rooted_dirt") => b.state("dirt"),
        (Tool::Shovel, "dirt" | "grass_block" | "podzol" | "mycelium" | "coarse_dirt" | "rooted_dirt") => b.state("dirt_path"),
        (Tool::Axe, _) if n.ends_with("_log") || n.ends_with("_wood") || n.ends_with("_stem") || n.ends_with("_hyphae") => {
            let axis = b.property(id, "axis").unwrap_or("y");
            b.state(&format!("stripped_{n}[axis={axis}]"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::Land;
    use crate::blocks::tests::Field;

    fn hit(at: At, face: usize, point: [f64; 3]) -> Hit {
        Hit { at, face, distance: 2.0, point }
    }
    fn put(w: &mut Field, item: &str, h: Hit, yaw: f32) -> Option<Vec<(At, String)>> {
        let item = w.blocks.item(item).unwrap();
        let made = place(w, item, &h, yaw, false)?;
        for &(p, id) in &made {
            w.set(p[0], p[1], p[2], id);
        }
        Some(made.into_iter().map(|(p, id)| (p, w.blocks.names[id as usize].clone())).collect())
    }
    const TOP: [f64; 3] = [0.5, 64.0, 0.5];
    #[test]
    fn torches_go_on_floors_and_on_walls_but_not_on_ceilings() {
        let mut w = Field::new();
        assert_eq!(put(&mut w, "torch", hit([0, 63, 0], 1, TOP), 0.0).unwrap(), [([0, 64, 0], "torch".into())]);
        w.put([4, 66, 0], "stone");
        // Against its western side the torch looks west.
        assert_eq!(put(&mut w, "torch", hit([4, 66, 0], 4, [4.0, 66.5, 0.5]), 0.0).unwrap(), [([3, 66, 0], "wall_torch[facing=west]".into())]);
        assert!(stands(&w, [3, 66, 0], w.id("wall_torch[facing=west]")));
        assert!(put(&mut w, "torch", hit([4, 66, 0], 0, [4.5, 66.0, 0.5]), 0.0).is_none());
        w.set(4, 66, 0, 0);
        assert!(!stands(&w, [3, 66, 0], w.id("wall_torch[facing=west]")));
        assert!(put(&mut w, "ladder", hit([0, 63, 5], 1, [0.5, 64.0, 5.5]), 0.0).is_none());
    }
    #[test]
    fn two_chests_side_by_side_become_one_and_part_again() {
        let mut w = Field::new();
        let name = |w: &Field, p: At| w.blocks.names[crate::blocks::World::block(w, p[0], p[1], p[2]).unwrap() as usize].clone();
        // Someone who looks south puts them down facing north: its right is the east.
        let (a, b, c) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
        put(&mut w, "chest", hit([0, 63, 0], 1, TOP), 0.0).unwrap();
        let id = |w: &Field, p: At| crate::blocks::World::block(w, p[0], p[1], p[2]).unwrap();
        assert_eq!(halves(&w, a, id(&w, a)), (a, None));
        put(&mut w, "chest", hit([1, 63, 0], 1, [1.5, 64.0, 0.5]), 0.0).unwrap();
        let joined = join(&w, a, id(&w, a));
        w.set(0, 64, 0, joined);
        assert_eq!([name(&w, a), name(&w, b)], ["chest[facing=north,type=left]", "chest[facing=north,type=right]"]);
        // Whichever is opened, the same half comes first.
        assert_eq!((halves(&w, a, id(&w, a)), halves(&w, b, id(&w, b))), ((b, Some(a)), (b, Some(a))));
        // A third stays alone, and so does one whose other half is gone.
        put(&mut w, "chest", hit([2, 63, 0], 1, [2.5, 64.0, 0.5]), 0.0).unwrap();
        assert_eq!(name(&w, c), "chest[facing=north,type=single]");
        w.set(1, 64, 0, 0);
        let alone = join(&w, a, id(&w, a));
        assert_eq!(w.blocks.names[alone as usize], "chest[facing=north,type=single]");
    }
    #[test]
    fn a_door_is_two_blocks_and_a_pair_opens_apart() {
        let mut w = Field::new();
        // Looking south (yaw 0), a little to the left of the middle: +x is to the left.
        let a = put(&mut w, "oak_door", hit([0, 63, 0], 1, [0.7, 64.0, 0.5]), 0.0).unwrap();
        assert_eq!(a, [([0, 64, 0], "oak_door[facing=south,half=lower,hinge=left,open=false]".into()), ([0, 65, 0], "oak_door[facing=south,half=upper,hinge=left,open=false]".into())]);
        let b = put(&mut w, "oak_door", hit([-1, 63, 0], 1, [-0.3, 64.0, 0.5]), 0.0).unwrap();
        assert!(b[0].1.contains("hinge=right"), "{b:?}");
        assert!(stands(&w, [0, 64, 0], w.id(&a[0].1)));
        w.set(0, 65, 0, 0);
        assert!(!stands(&w, [0, 64, 0], w.id(&a[0].1)));
        // No room above.
        w.put([9, 65, 0], "stone");
        assert!(put(&mut w, "oak_door", hit([9, 63, 0], 1, [9.5, 64.0, 0.5]), 0.0).is_none());
    }
    #[test]
    fn fences_join_and_stairs_turn_corners() {
        let mut w = Field::new();
        w.put([1, 64, 0], "stone");
        let f = put(&mut w, "oak_fence", hit([0, 63, 0], 1, TOP), 0.0).unwrap();
        assert_eq!(f[0].1, "oak_fence[east=true,north=false,south=false,west=false]");
        // One climbs east, the next beyond it north: an outer corner. The rule is the game's own.
        w.put([5, 64, 5], "oak_stairs[facing=north,half=bottom,shape=straight]");
        let s = put(&mut w, "oak_stairs", hit([4, 63, 5], 1, [4.5, 64.0, 5.5]), -std::f32::consts::FRAC_PI_2).unwrap();
        assert_eq!(s[0].1, "oak_stairs[facing=east,half=bottom,shape=outer_left]");
        w.put([3, 64, 5], "oak_stairs[facing=south,half=bottom,shape=straight]");
        w.set(5, 64, 5, 0);
        assert_eq!(w.blocks.names[join(&w, [4, 64, 5], w.id("oak_stairs[facing=east,half=bottom,shape=straight]")) as usize], "oak_stairs[facing=east,half=bottom,shape=inner_right]");
    }
    #[test]
    fn logs_lie_along_the_face_and_slabs_fill_up() {
        let mut w = Field::new();
        w.put([4, 66, 0], "stone");
        assert_eq!(put(&mut w, "oak_log", hit([4, 66, 0], 5, [5.0, 66.5, 0.5]), 0.0).unwrap()[0].1, "oak_log[axis=x]");
        assert_eq!(put(&mut w, "oak_log", hit([0, 63, 0], 1, TOP), 0.0).unwrap()[0].1, "oak_log[axis=y]");
        assert_eq!(put(&mut w, "oak_slab", hit([4, 66, 0], 4, [4.0, 66.8, 0.5]), 0.0).unwrap()[0].1, "oak_slab[type=top]");
        assert_eq!(put(&mut w, "oak_slab", hit([9, 63, 0], 1, [9.5, 64.0, 0.5]), 0.0).unwrap()[0].1, "oak_slab[type=bottom]");
        assert_eq!(put(&mut w, "oak_slab", hit([9, 64, 0], 1, [9.5, 64.5, 0.5]), 0.0).unwrap(), [([9, 64, 0], "oak_slab[type=double]".into())]);
    }
    #[test]
    fn crops_want_a_field() {
        let mut w = Field::new();
        let crop = w.id("wheat[age=0]");
        assert!(!stands(&w, [0, 64, 0], crop));
        w.put([0, 63, 0], "farmland[moisture=0]");
        assert!(stands(&w, [0, 64, 0], crop));
        assert_eq!(worked(&w.blocks, w.blocks.grass, Tool::Hoe), Some(w.id("farmland[moisture=0]")));
    }
}
