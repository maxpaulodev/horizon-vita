//! Needs the tables the converter makes, which hold what is Minecraft's: `HORIZON_VITA_GAME` is the folder with `land`.
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::format::{Column, State, USUAL};
use horizon_vita_land::{Ground, Land, Source, Works, state_name, tables};
use std::collections::HashMap;
use std::sync::Arc;

type At = (i32, i32);
fn around(at: At) -> [At; 9] {
    std::array::from_fn(|i| (at.0 + i as i32 % 3 - 1, at.1 + i as i32 / 3 - 1))
}

/// A forest's columns, by a maker of their own that comes from this side.
fn forest(land: &Arc<Land>, [x, z]: [i32; 2], back: bool) -> HashMap<At, Column> {
    let mut m = land.maker();
    let within = |r: i32| {
        let mut all: Vec<At> = (-r..=r).flat_map(|a| (-r..=r).map(move |b| (x + a, z + b))).collect();
        if back {
            all.reverse();
        }
        all
    };
    let bare: HashMap<At, Ground> = within(4).into_iter().map(|at| (at, m.ground(at.0, at.1).unwrap())).collect();
    let works: HashMap<At, Works> = within(3).into_iter().map(|at| (at, m.work(around(at).map(|n| &bare[&n])))).collect();
    within(2).into_iter().map(|at| (at, m.column(&m.finish(&bare[&at], around(at).map(|n| &works[&n]))))).collect()
}

#[test]
fn a_forest_is_the_same_from_wherever_one_comes_and_no_tree_ends_at_a_border() {
    let Ok(root) = std::env::var("HORIZON_VITA_GAME") else { return };
    let root = std::path::PathBuf::from(root).join("land");
    let source = Source::read(&root, None).unwrap();
    // The game's own numbers for blocks.
    let names = (0..source.registry.len()).map(|i| state_name(source.registry, i));
    let blocks = Blocks::new(&names.map(|name| State { name: name.into(), flags: USUAL, ..Default::default() }).collect::<Vec<_>>());
    let land = Arc::new(Land::new(&source, &blocks, &tables::tints(&root).unwrap(), 960).unwrap());
    let leaves: Vec<bool> = (0..source.registry.len()).map(|i| state_name(source.registry, i).contains("_leaves")).collect();
    // A swamp of mangroves, whose crowns hang over every border.
    let (one, other) = (forest(&land, [30, 18], false), forest(&land, [30, 18], true));
    let mut ends = [0u32; 16];
    for (at, c) in &one {
        let dense = |c: &Column| -> Vec<u16> { c.sections.iter().flat_map(|s| s.as_ref().map_or(vec![0; 4096], |s| s.blocks.to_vec())).collect() };
        let own = dense(c);
        assert!(own == dense(&other[at]), "{at:?}");
        let Some(west) = one.get(&(at.0 - 1, at.1)).map(dense) else { continue };
        for (i, b) in own.iter().enumerate() {
            let before = if i & 15 == 0 { west[i + 15] } else { own[i - 1] };
            ends[i & 15] += (leaves[*b as usize] != leaves[before as usize]) as u32;
        }
    }
    let inner = ends[1..].iter().sum::<u32>() as f32 / 15.0;
    assert!(inner > 100.0 && (0.85..1.15).contains(&(ends[0] as f32 / inner)), "{ends:?}");
}
