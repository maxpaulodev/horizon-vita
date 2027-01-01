//! The recipe book beside the bag and the crafting table (`RecipeBookComponent`, `RecipeBookPage`, `RecipeButton`,
//! `OverlayRecipeComponent`, `GhostSlots`).
use crate::bag::{self, Room, sprite};
use crate::hud::{self, GREY, WHITE, item, width};
use crate::render::Renderer;
use crate::windows::At;
use horizon_vita_core::art;
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::items::{self, Inventory, Stack};
use horizon_vita_core::recipes::{NONE, Recipe, Recipes};
use horizon_vita_core::window::{Slot, Window};

/// Recipes of one group, which share a button; for the first of them, so many, one has what it takes.
#[derive(Clone, Debug, PartialEq)]
struct Group {
    all: Vec<usize>,
    can: usize,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    pub open: bool,
    /// Those too that one has not the things for.
    pub all: bool,
    tab: usize,
    page: usize,
    find: String,
    groups: Vec<Group>,
    /// What the groups were worked out for.
    seen: Vec<(u16, u8)>,
    /// The group whose recipes are all to be seen.
    over: Option<usize>,
    /// Shown on the grid, but not there.
    ghost: Option<usize>,
    time: f32,
}
/// The pictures on its tabs.
const TABS: [&[&str]; 5] = [&["compass"], &["iron_axe", "golden_sword"], &["bricks"], &["lava_bucket", "apple"], &["redstone"]];
const NAMES: [&str; 5] = ["Search", "Tools and weapons", "Building Blocks", "Miscellaneous", "Redstone"];
/// Which page of the recipes each tab has.
const PAGES: [Option<u8>; 5] = [None, Some(0), Some(1), Some(2), Some(3)];
const EACH: usize = 20;
/// Seconds one of a group is shown.
const TURN: f32 = 1.5;

impl Book {
    pub fn tick(&mut self, dt: f32) {
        self.time += dt;
    }
    /// Everything is to be looked up again.
    fn anew(&mut self) {
        (self.seen, self.over) = (vec![(NONE, 0)], None);
    }
    pub fn look_up(&mut self, book: &Recipes, w: &Window, bag: &Inventory, blocks: &Blocks) {
        let now: Vec<(u16, u8)> = bag.slots.iter().chain(&w.grid).map(|s| (s.item, s.count)).collect();
        if now == self.seen || !self.open {
            return;
        }
        // What lies on the grid can be laid out anew.
        let mut have: Vec<(u16, u16)> = Vec::new();
        for (item, n) in now.iter().filter(|n| n.1 > 0) {
            match have.iter_mut().find(|h| h.0 == *item) {
                Some(h) => h.1 += *n as u16,
                None => have.push((*item, *n as u16)),
            }
        }
        let some: Vec<bool> = book.sets.iter().map(|s| have.iter().any(|h| s.contains(&h.0))).collect();
        let can = |r: &Recipe| {
            let cells = || r.cells.iter().filter(|c| **c != NONE);
            if !cells().all(|&c| some[c as usize]) {
                return false;
            }
            let mut left = have.clone();
            cells().all(|&c| left.iter_mut().filter(|l| l.1 > 0 && book.sets[c as usize].contains(&l.0)).max_by_key(|l| l.1).map(|l| l.1 -= 1).is_some())
        };
        let side = w.side() as u8;
        let word = self.find.to_lowercase();
        self.groups.clear();
        let mut places: std::collections::HashMap<(u8, u16), usize> = std::collections::HashMap::new();
        for (i, r) in book.craft.iter().enumerate() {
            if !Recipes::on(r, side) || PAGES[self.tab].is_some_and(|p| p != r.page) || !word.is_empty() && !hud::called(blocks, &r.makes).to_lowercase().contains(&word) {
                continue;
            }
            let can = can(r);
            if !can && !self.all {
                continue;
            }
            match places.get(&(r.page, r.group)).filter(|_| r.group > 0) {
                Some(&g) => {
                    let g = &mut self.groups[g];
                    g.all.insert(if can { g.can } else { g.all.len() }, i);
                    g.can += can as usize;
                }
                None => {
                    places.insert((r.page, r.group), self.groups.len());
                    self.groups.push(Group { all: vec![i], can: can as usize });
                }
            }
        }
        self.seen = now;
        self.page = self.page.min(self.pages() - 1);
        self.over = self.over.filter(|&g| g < self.groups.len());
    }
    fn pages(&self) -> usize {
        self.groups.len().div_ceil(EACH).max(1)
    }
    fn shown(&self) -> &[Group] {
        &self.groups[(self.page * EACH).min(self.groups.len())..self.groups.len().min((self.page + 1) * EACH)]
    }
    /// The recipe a button shows now.
    fn recipe(&self, at: At) -> Option<usize> {
        match at {
            At::Recipe(k) => self.shown().get(k).map(|g| g.all[(self.time / TURN) as usize % g.all.len()]),
            At::Other(k) => self.groups.get(self.over?)?.all.get(k).copied(),
            _ => None,
        }
    }
    /// Everything on it one can go to, from its corner, in the game's pixels.
    pub fn places(&self, [x, y]: [f32; 2]) -> Vec<(At, [f32; 4])> {
        if let Some(n) = self.over.and_then(|g| self.groups.get(g)).map(|g| g.all.len()) {
            let ([left, top], wide) = self.over_at([x, y]);
            return (0..n).map(|k| (At::Other(k), [left + 4.0 + (k % wide) as f32 * 25.0, top + 5.0 + (k / wide) as f32 * 25.0, 24.0, 24.0])).collect();
        }
        let mut out: Vec<(At, [f32; 4])> = (0..TABS.len()).map(|i| (At::Tab(i), [x - 30.0, y + 3.0 + 27.0 * i as f32, 30.0, 27.0])).collect();
        out.push((At::Find, [x + 25.0, y + 13.0, 81.0, 14.0]));
        out.push((At::Filter, [x + 110.0, y + 12.0, 26.0, 16.0]));
        out.extend((0..self.shown().len()).map(|k| (At::Recipe(k), [x + 11.0 + (k % 5) as f32 * 25.0, y + 31.0 + (k / 5) as f32 * 25.0, 25.0, 25.0])));
        if self.page > 0 {
            out.push((At::Turn(false), [x + 38.0, y + 137.0, 12.0, 17.0]));
        }
        if self.page + 1 < self.pages() {
            out.push((At::Turn(true), [x + 93.0, y + 137.0, 12.0, 17.0]));
        }
        out
    }
    fn over_at(&self, [x, y]: [f32; 2]) -> ([f32; 2], usize) {
        let n = self.over.and_then(|g| self.groups.get(g)).map_or(1, |g| g.all.len());
        let wide = n.min(if n <= 16 { 4 } else { 5 });
        let high = n.div_ceil(wide.max(1));
        ([x + 73.0 - wide as f32 * 12.5 - 4.0, y + 83.0 - high as f32 * 12.5 - 5.0], wide.max(1))
    }
    pub fn turn(&mut self, by: i32) {
        self.page = (self.page as i32 + by).clamp(0, self.pages() as i32 - 1) as usize;
        self.over = None;
    }
    /// The next tab, or the one before.
    pub fn leaf(&mut self, by: i32) {
        self.tab = (self.tab as i32 + by).rem_euclid(TABS.len() as i32) as usize;
        self.page = 0;
        self.anew();
    }
    pub fn search(&mut self, word: &str) {
        self.find = word.trim().into();
        (self.tab, self.page) = (0, 0);
        self.anew();
    }
    pub fn word(&self) -> &str {
        &self.find
    }
    /// Closes the list of a group. Whether there was one.
    pub fn back(&mut self) -> bool {
        self.over.take().is_some()
    }
    /// Something was done with the grid: it is no longer a ghost's.
    pub fn touched(&mut self) {
        self.ghost = None;
    }
    /// A button is pressed: `all` for as many as go, `more` for the others of its group. Where the pointer goes, if anywhere.
    pub fn press(&mut self, at: At, all: bool, more: bool, w: &mut Window, bag: &mut Inventory, book: &Recipes, blocks: &Blocks) -> Option<At> {
        match at {
            At::Button => {
                self.open = !self.open;
                self.anew();
            }
            At::Tab(i) => {
                (self.tab, self.page) = (i, 0);
                self.anew();
            }
            At::Filter => {
                (self.all, self.page) = (!self.all, 0);
                self.anew();
            }
            At::Turn(on) => {
                self.turn(if on { 1 } else { -1 });
                let still = if on { self.page + 1 < self.pages() } else { self.page > 0 };
                return Some(if still { at } else { At::Turn(!on) });
            }
            At::Recipe(k) if more => {
                let g = self.page * EACH + k;
                if self.groups.get(g).is_some_and(|g| g.all.len() > 1) {
                    self.over = Some(g);
                    return Some(At::Other(0));
                }
            }
            At::Recipe(_) | At::Other(_) => {
                let i = self.recipe(at)?;
                self.ghost = (!w.lay(&book.craft[i], all, bag, book, blocks)).then_some(i);
                if let (At::Other(_), Some(g)) = (at, self.over.take()) {
                    return Some(At::Recipe(g % EACH));
                }
            }
            _ => {}
        }
        None
    }

    /// The button that opens it, `[x, y]` its corner.
    pub fn draw_button(&self, r: &mut Renderer, [x, y]: [f32; 2], px: f32, on: bool) {
        sprite(r, if on { "gui/sprites/recipe_book/button_highlighted" } else { "gui/sprites/recipe_book/button" }, x * px, y * px, px);
    }
    pub fn draw(&self, r: &mut Renderer, room: Room, corner: [f32; 2], px: f32, at: At) {
        let Room { sim, blocks, models, .. } = room;
        let [x, y] = corner;
        let thing = |n: &str| items::by_name(blocks, n).map_or_else(Stack::default, |i| Stack::new(i, 1));
        // The tabs lie under its edge, the chosen one over it.
        for i in 0..TABS.len() {
            let on = i == self.tab;
            sprite(r, if on { "gui/sprites/recipe_book/tab_selected" } else { "gui/sprites/recipe_book/tab" }, (x - 30.0 - if on { 2.0 } else { 0.0 }) * px, (y + 3.0 + 27.0 * i as f32) * px, px);
        }
        if let Some(p) = art::named("gui/recipe_book") {
            r.picture(x * px, y * px, 147.0 * px, 166.0 * px, p);
        }
        for (i, icons) in TABS.iter().enumerate() {
            let on = i == self.tab;
            let (left, top) = (x - 30.0 - if on { 2.0 } else { 0.0 }, y + 3.0 + 27.0 * i as f32);
            if on {
                sprite(r, "gui/sprites/recipe_book/tab_selected", left * px, top * px, px);
            }
            if at == At::Tab(i) {
                r.rect((left + 3.0) * px, (top + 3.0) * px, 27.0 * px, 21.0 * px, [255, 255, 255, 70]);
            }
            let wide = if icons.len() > 1 { 27.0 } else { 16.0 };
            for (k, n) in icons.iter().enumerate() {
                let to = left + (35.0 - wide) / 2.0 + if icons.len() > 1 { -1.0 } else { 0.0 } + k as f32 * 11.0;
                item(r, to.floor() * px, (top + 5.0) * px, 16.0 * px, thing(n), sim, blocks, models);
            }
        }
        // The line to write on, and whether all are shown.
        let (word, color) = if self.find.is_empty() { ("Search...", [127, 127, 127, 255]) } else { (self.find.as_str(), WHITE) };
        if at == At::Find {
            r.rect((x + 24.0) * px, (y + 12.0) * px, 83.0 * px, 16.0 * px, WHITE);
        }
        r.rect((x + 25.0) * px, (y + 13.0) * px, 81.0 * px, 14.0 * px, [0, 0, 0, 255]);
        let mut word = word.to_string();
        while width(&word, 1.0) > 73.0 {
            word.remove(0);
        }
        r.text((x + 29.0) * px, (y + 16.0) * px, px, &word, color);
        let filter = match (self.all, at == At::Filter) {
            (false, false) => "gui/sprites/recipe_book/filter_enabled",
            (false, true) => "gui/sprites/recipe_book/filter_enabled_highlighted",
            (true, false) => "gui/sprites/recipe_book/filter_disabled",
            (true, true) => "gui/sprites/recipe_book/filter_disabled_highlighted",
        };
        sprite(r, filter, (x + 110.0) * px, (y + 12.0) * px, px);
        if self.groups.is_empty() {
            for (i, l) in if self.find.is_empty() { ["Nothing can be made", "of what you have.", "Wood is a good start."] } else { ["There is nothing", "called that here.", ""] }.iter().enumerate() {
                r.text((x + 14.0) * px, (y + 40.0 + 11.0 * i as f32) * px, px, l, GREY);
            }
        }
        for (k, g) in self.shown().iter().enumerate() {
            let (left, top) = (x + 11.0 + (k % 5) as f32 * 25.0, y + 31.0 + (k / 5) as f32 * 25.0);
            let many = g.all.len() > 1;
            let back = match (g.can > 0, many) {
                (true, true) => "gui/sprites/recipe_book/slot_many_craftable",
                (true, false) => "gui/sprites/recipe_book/slot_craftable",
                (false, true) => "gui/sprites/recipe_book/slot_many_uncraftable",
                (false, false) => "gui/sprites/recipe_book/slot_uncraftable",
            };
            sprite(r, back, left * px, top * px, px);
            let on = at == At::Recipe(k);
            if on {
                sprite(r, "gui/sprites/recipe_book/slot_highlight_back", left * px, top * px, px);
            }
            if let Some(i) = self.recipe(At::Recipe(k)) {
                let made = sim.book.craft[i].makes;
                let same = g.all.iter().all(|&i| sim.book.craft[i].makes.item == made.item);
                if many && same {
                    item(r, (left + 5.0) * px, (top + 5.0) * px, 16.0 * px, Stack { count: 1, ..made }, sim, blocks, models);
                }
                let off = if many && same { 3.0 } else { 4.0 };
                item(r, (left + off) * px, (top + off) * px, 16.0 * px, Stack { count: 1, ..made }, sim, blocks, models);
            }
        }
        r.settle();
        if let At::Recipe(k) = at && k < self.shown().len() {
            sprite(r, "gui/sprites/recipe_book/slot_highlight_front", (x + 11.0 + (k % 5) as f32 * 25.0) * px, (y + 31.0 + (k / 5) as f32 * 25.0) * px, px);
        }
        if self.pages() > 1 {
            let text = format!("{}/{}", self.page + 1, self.pages());
            r.text((x + 11.0 + (125.0 - width(&text, 1.0)) / 2.0).floor() * px, (y + 141.0) * px, px, &text, WHITE);
            for (there, on, name, left) in [(self.page > 0, at == At::Turn(false), "page_backward", 38.0), (self.page + 1 < self.pages(), at == At::Turn(true), "page_forward", 93.0)] {
                if there {
                    sprite(r, &format!("gui/sprites/recipe_book/{name}{}", if on { "_highlighted" } else { "" }), (x + left) * px, (y + 137.0) * px, px);
                }
            }
        }
        if let Some(g) = self.over.and_then(|g| self.groups.get(g)) {
            self.draw_over(r, room, corner, px, at, g);
        }
    }
    /// The recipes of a group, each as it lies on the grid.
    fn draw_over(&self, r: &mut Renderer, room: Room, corner: [f32; 2], px: f32, at: At, g: &Group) {
        let ([x, y], wide) = self.over_at(corner);
        if let Some(p) = art::named("gui/sprites/recipe_book/overlay_recipe") {
            bag::frame(r, p, [x * px, y * px, (wide as f32 * 25.0 + 8.0) * px, (g.all.len().div_ceil(wide) as f32 * 25.0 + 8.0) * px], 4.0, px);
        }
        for (k, &i) in g.all.iter().enumerate() {
            let (left, top) = (x + 4.0 + (k % wide) as f32 * 25.0, y + 5.0 + (k / wide) as f32 * 25.0);
            let back = ["crafting_overlay", "crafting_overlay_highlighted", "crafting_overlay_disabled", "crafting_overlay_disabled_highlighted"][(k >= g.can) as usize * 2 + (at == At::Other(k)) as usize];
            sprite(r, &format!("gui/sprites/recipe_book/{back}"), left * px, top * px, px);
            let recipe = &room.sim.book.craft[i];
            for (cell, set) in Recipes::spots(recipe, 3) {
                let one = &room.sim.book.sets[set as usize];
                let s = Stack::new(one[(self.time / TURN) as usize % one.len()], 1);
                item(r, (left + 2.0 + (cell % 3) as f32 * 7.0) * px, (top + 2.0 + (cell / 3) as f32 * 7.0) * px, 6.0 * px, s, room.sim, room.blocks, room.models);
            }
        }
        r.settle();
    }
    /// What a recipe one lacks something for would take, on the grid; `[left, top]` is the window's corner on the screen.
    pub fn draw_ghost(&self, r: &mut Renderer, room: Room, w: &Window, [left, top]: [f32; 2], px: f32) {
        let Some(recipe) = self.ghost.and_then(|i| room.sim.book.craft.get(i)) else { return };
        let mut there: Vec<(Slot, Stack)> = Recipes::spots(recipe, w.side()).into_iter().map(|(i, set)| {
            let one = &room.sim.book.sets[set as usize];
            (Slot::Grid(i), Stack::new(one[(self.time / TURN) as usize % one.len()], 1))
        }).collect();
        there.push((Slot::Made, recipe.makes));
        let slots = w.slots();
        for (s, what) in there {
            let Some(p) = slots.iter().find(|t| t.0 == s).map(|t| t.1) else { continue };
            let (x, y) = (left + p[0] as f32 * px, top + p[1] as f32 * px);
            r.rect(x, y, 16.0 * px, 16.0 * px, [255, 0, 0, 48]);
            item(r, x, y, 16.0 * px, what, room.sim, room.blocks, room.models);
            r.settle();
            r.rect(x, y, 16.0 * px, 16.0 * px, [255, 255, 255, 48]);
        }
    }
    /// What the pointer is on.
    pub fn told(&self, sim: &horizon_vita_core::sim::Sim, blocks: &Blocks, at: At) -> Vec<(String, [u8; 4])> {
        let say = |s: &str| vec![(s.to_string(), WHITE)];
        match at {
            At::Button => say("Recipe Book"),
            At::Tab(i) => say(NAMES[i]),
            At::Find => say("Search"),
            At::Filter => say(if self.all { "Showing All" } else { "Showing Craftable" }),
            At::Turn(on) => say(if on { "Next Page" } else { "Previous Page" }),
            At::Recipe(k) => {
                let Some(i) = self.recipe(at) else { return Vec::new() };
                let mut out = bag::about(blocks, &sim.book.craft[i].makes).0;
                if self.shown()[k].all.len() > 1 {
                    out.push(("Square: more recipes".into(), GREY));
                }
                out
            }
            At::Other(_) => self.recipe(at).map_or(Vec::new(), |i| bag::about(blocks, &sim.book.craft[i].makes).0),
            At::Slot(_) => Vec::new(),
        }
    }
}
