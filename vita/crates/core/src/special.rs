//! Recipes that look at more than which items lie there: dyeing, maps, fireworks, banners, books, mending
//! (`CustomRecipe` and its kinds), and what the smaller tables make: anvil, grindstone, smithing, loom, cartography.
use crate::blocks::Blocks;
use crate::enchant;
use crate::extra::Burst;
use crate::items::{self, Stack, by_name, most, name};
use crate::looks::COLORS;
use crate::wares;

/// `DyeColor.getTextureDiffuseColor` and `getFireworkColor`.
pub const DYES: [u32; 16] = [0xf9fffe, 0xf9801d, 0xc74ebd, 0x3ab3da, 0xfed83d, 0x80c71f, 0xf38baa, 0x474f52, 0x9d9d97, 0x169c9c, 0x8932b8, 0x3c44aa, 0x835432, 0x5e7c16, 0xb02e26, 0x1d1d21];
pub const SPARKS: [u32; 16] = [15790320, 15435844, 12801229, 6719955, 14602026, 4312372, 14188952, 4408131, 11250603, 2651799, 8073150, 2437522, 5320730, 3887386, 11743532, 1973019];

/// The color of a dye.
pub fn dye(n: &str) -> Option<u8> {
    let c = n.strip_suffix("_dye")?;
    COLORS.iter().position(|d| *d == c).map(|i| i as u8)
}
/// `DyedItemColor.applyDyes`.
pub fn blend(old: Option<u32>, dyes: &[u8]) -> u32 {
    let all: Vec<u32> = old.into_iter().chain(dyes.iter().map(|&d| DYES[d as usize])).collect();
    let (mut sum, mut bright) = ([0u32; 3], 0);
    for c in &all {
        let p = [c >> 16 & 255, c >> 8 & 255, c & 255];
        bright += p.iter().max().unwrap();
        (0..3).for_each(|i| sum[i] += p[i]);
    }
    let n = all.len().max(1) as u32;
    let p = sum.map(|v| v / n);
    let (level, top) = (bright as f32 / n as f32, *p.iter().max().unwrap() as f32);
    p.iter().fold(0, |c, &v| c << 8 | if top > 0.0 { (v as f32 * level / top) as u32 } else { 0 })
}

/// What a grid makes that no plain recipe tells of, and what stays in it instead of being used up.
pub fn craft(grid: &[Stack], side: usize, blocks: &Blocks) -> Option<(Stack, Vec<usize>)> {
    let full: Vec<usize> = (0..grid.len()).filter(|&i| !grid[i].empty()).collect();
    if full.is_empty() {
        return None;
    }
    let names: Vec<String> = full.iter().map(|&i| name(blocks, grid[i].item)).collect();
    let make = |n: &str, count: u8| by_name(blocks, n).map(|i| Stack::new(i, count));
    let of = |i: usize| grid[full[i]];
    let plain = |s: Stack| Some((s, Vec::new()));
    let find = |f: &dyn Fn(&str) -> bool| names.iter().position(|n| f(n));
    let many = |f: &dyn Fn(&str) -> bool| names.iter().filter(|n| f(n)).count();
    let book = wares::book();
    // Shulker boxes and bundles keep what is in them.
    if full.len() == 2 {
        for (from, by, to) in &book.turns {
            for (a, b) in [(0, 1), (1, 0)] {
                if from.contains(&names[a]) && by.contains(&names[b]) && names[a] != *to {
                    return plain(Stack { more: of(a).more, worn: of(a).worn, ..make(to, 1)? });
                }
            }
        }
    }
    // Leather and the like, in any mix of colours.
    let dyes: Vec<u8> = names.iter().filter_map(|n| dye(n)).collect();
    if let Some(i) = find(&|n| book.dyed.iter().any(|d| d == n))
        && !dyes.is_empty()
        && dyes.len() + 1 == full.len()
    {
        let old = of(i).more.get().color;
        let c = blend((old > 0).then_some(old & 0xff_ffff), &dyes);
        return plain(Stack { count: 1, ..of(i) }.with(|e| e.color = 1 << 24 | c));
    }
    // `RepairItemRecipe`: two worn ones are one better, without enchantments.
    if full.len() == 2 && names[0] == names[1] && of(0).info().is_some_and(|i| i.lasts > 0) && of(0).count == 1 && of(1).count == 1 {
        let lasts = of(0).info()?.lasts as i32;
        let left = lasts - of(0).worn as i32 + lasts - of(1).worn as i32 + lasts * 5 / 100;
        let e = [of(0).more.get(), of(1).more.get()];
        let new = make(&names[0], 1)?.with(|n| {
            for (id, l) in e.iter().flat_map(|e| &e.enchants).filter(|e| wares::enchants()[e.0 as usize].is('c')) {
                n.enchant(*id, n.level(*id).max(*l));
            }
        });
        return plain(Stack { worn: (lasts - left).max(0) as u16, ..new });
    }
    // Maps: paper round one makes it wider, an empty one beside it copies it.
    if let Some(i) = find(&|n| n == "filled_map") {
        if side == 3 && full.len() == 9 && full[i] == 4 && many(&|n| n == "paper") == 8 {
            return plain(Stack { count: 1, ..of(i) }.with(|e| e.kept[0] = 1));
        }
        if many(&|n| n == "map") + 1 == full.len() && full.len() > 1 {
            return plain(Stack { count: full.len() as u8, ..of(i) });
        }
        return None;
    }
    // Fireworks.
    let powder = many(&|n| n == "gunpowder");
    if many(&|n| n == "paper") == 1 && (1..=3).contains(&powder) && many(&|n| n == "firework_star") + powder + 1 == full.len() {
        let bursts: Vec<Burst> = (0..full.len()).filter(|&i| names[i] == "firework_star").flat_map(|i| of(i).more.get().bursts.clone()).collect();
        return plain(make("firework_rocket", 3)?.with(|e| (e.flight, e.bursts) = (powder as u8, bursts)));
    }
    if powder == 1 && !dyes.is_empty() {
        let (mut b, mut shaped) = (Burst { colors: dyes.iter().map(|&d| SPARKS[d as usize]).collect(), ..Default::default() }, false);
        for n in names.iter().filter(|n| dye(n).is_none() && *n != "gunpowder") {
            let shape = match n.as_str() {
                "fire_charge" => 1,
                "gold_nugget" => 2,
                "feather" => 4,
                "glowstone_dust" if !b.twinkle => {
                    b.twinkle = true;
                    continue;
                }
                "diamond" if !b.trail => {
                    b.trail = true;
                    continue;
                }
                n if n.ends_with("_head") || n.ends_with("_skull") => 3,
                _ => return None,
            };
            if std::mem::replace(&mut shaped, true) {
                return None;
            }
            b.shape = shape;
        }
        return plain(make("firework_star", 1)?.with(|e| e.bursts = vec![b]));
    }
    if let Some(i) = find(&|n| n == "firework_star")
        && !dyes.is_empty()
        && dyes.len() + 1 == full.len()
    {
        return plain(Stack { count: 1, ..of(i) }.with(|e| e.bursts.iter_mut().for_each(|b| b.fades = dyes.iter().map(|&d| SPARKS[d as usize]).collect())));
    }
    // A banner copied onto a plain one of its colour stays; onto a shield it goes.
    if full.len() == 2 && names.iter().all(|n| n.ends_with("_banner")) && names[0] == names[1] {
        let (a, b) = (of(0).more.get().layers.len(), of(1).more.get().layers.len());
        let from = if a > 0 && b == 0 { 0 } else if b > 0 && a == 0 { 1 } else { return None };
        return Some((Stack { count: 1, ..of(from) }, vec![full[from]]));
    }
    if full.len() == 2
        && let (Some(s), Some(b)) = (find(&|n| n == "shield"), find(&|n| n.ends_with("_banner")))
        && of(s).more.get().ground == 0
    {
        let color = COLORS.iter().position(|c| names[b].strip_suffix("_banner") == Some(c))? as u8;
        let layers = of(b).more.get().layers.clone();
        return plain(of(s).with(|e| (e.ground, e.layers) = (color + 1, layers)));
    }
    if let Some(i) = find(&|n| n == "written_book") {
        let blank = many(&|n| n == "writable_book");
        let old = of(i).more.get().kept[0];
        return (blank > 0 && blank + 1 == full.len() && old < 2).then(|| (Stack { count: blank as u8, ..of(i) }.with(|e| e.kept[0] = old + 1), vec![full[i]]));
    }
    // Eight arrows round a lingering potion.
    if side == 3 && full.len() == 9 && names[4] == "lingering_potion" && many(&|n| n == "arrow") == 8 {
        let e = of(4).more.get();
        return plain(make("tipped_arrow", 8)?.with(|n| (n.potion, n.effects) = (e.potion, e.effects.clone())));
    }
    // Four sherds or bricks, one for each side.
    if side == 3 && full == [1, 3, 5, 7] {
        let l = &wares::lists().sherds;
        let mut sides = [0; 4];
        for (i, n) in names.iter().enumerate() {
            sides[i] = if n == "brick" { 0 } else { l.iter().position(|s| s == n)? as u8 + 1 };
        }
        return plain(make("decorated_pot", 1)?.with(|e| e.sherds = sides));
    }
    None
}

/// `AnvilMenu.createResult`: what comes out, what it costs in levels, and how many of the second go into it (0: all).
pub fn anvil(a: &Stack, b: &Stack, title: &str, free: bool, blocks: &Blocks) -> Option<(Stack, i32, u8)> {
    if a.empty() {
        return None;
    }
    let e = a.more.get();
    let (first, second) = (name(blocks, a.item), if b.empty() { String::new() } else { name(blocks, b.item) });
    let info = a.info()?;
    let mut out = *a;
    let mut levels = e.enchants.clone();
    let (mut price, mut used) = (0i32, 0u8);
    let other = b.more.get();
    let tax = e.work as i32 + other.work as i32;
    if !b.empty() {
        let book = second == "enchanted_book" && !other.enchants.is_empty();
        if info.lasts > 0 && info.mends.contains(&second) {
            let mut n = 0;
            while n < b.count && out.worn > 0 {
                let by = out.worn.min(info.lasts / 4);
                out.worn -= by.max(1);
                price += 1;
                n += 1;
            }
            if n == 0 {
                return None;
            }
            used = n;
        } else {
            if !book && (first != second || info.lasts == 0) {
                return None;
            }
            if info.lasts > 0 && !book {
                let lasts = info.lasts as i32;
                let left = lasts - a.worn as i32 + lasts - b.worn as i32 + lasts * 12 / 100;
                let worn = (lasts - left).max(0) as u16;
                if worn < a.worn {
                    out.worn = worn;
                    price += 2;
                }
            }
            let (mut any, mut none) = (false, false);
            for &(id, l) in &other.enchants {
                let what = &wares::enchants()[id as usize];
                let now = levels.iter().find(|x| x.0 == id).map_or(0, |x| x.1);
                let mut level = if now == l { l + 1 } else { l.max(now) };
                let mut fits = enchant::fits(&first, id) || free || first == "enchanted_book";
                for x in levels.iter().filter(|x| x.0 != id && !enchant::agree(x.0, id)) {
                    let _ = x;
                    fits = false;
                    price += 1;
                }
                if !fits {
                    none = true;
                    continue;
                }
                any = true;
                level = level.min(what.most);
                levels.retain(|x| x.0 != id);
                levels.push((id, level));
                price += if book { (what.anvil / 2).max(1) } else { what.anvil } * level as i32;
                if a.count > 1 {
                    price = 40;
                }
            }
            if none && !any {
                return None;
            }
        }
    }
    let mut naming = 0;
    let title = title.trim();
    if title != e.name && !(title.is_empty() && e.name.is_empty()) && title != wares::title(&first) {
        naming = 1;
        price += 1;
    }
    if price <= 0 {
        return None;
    }
    let mut cost = tax + price;
    if naming == price && naming > 0 && cost >= 40 {
        cost = 39;
    }
    if cost >= 40 && !free {
        return None;
    }
    let mut work = (e.work).max(if b.empty() { 0 } else { other.work });
    if naming != price || naming == 0 {
        work = work.saturating_mul(2) + 1;
    }
    let out = out.with(|e| {
        levels.sort_unstable();
        (e.enchants, e.work) = (levels, work);
        if naming > 0 {
            e.name = title.chars().take(50).collect();
        }
    });
    Some((out, cost, used))
}

/// `GrindstoneMenu.computeResult`: what is left, and the experience that comes out at least.
pub fn grind(a: &Stack, b: &Stack, blocks: &Blocks) -> Option<(Stack, i32)> {
    let (one, two) = if a.empty() { (b, a) } else { (a, b) };
    if one.empty() || one.count > 1 || two.count > 1 {
        return None;
    }
    let info = one.info()?;
    let curse = |e: &(u8, u8)| wares::enchants()[e.0 as usize].is('c');
    let first = name(blocks, one.item);
    let e = one.more.get();
    let mut out = *one;
    let mut kept: Vec<(u8, u8)> = e.enchants.iter().copied().filter(curse).collect();
    let mut worth: i32 = 0;
    let mut count = |l: &[(u8, u8)]| worth += l.iter().filter(|x| !curse(x)).map(|x| *wares::enchants()[x.0 as usize].costs(x.1).start()).sum::<i32>();
    count(&e.enchants);
    if !two.empty() {
        if two.item != one.item {
            return None;
        }
        let o = two.more.get();
        count(&o.enchants);
        if info.lasts > 0 {
            let lasts = info.lasts as i32;
            let left = lasts - one.worn as i32 + lasts - two.worn as i32 + lasts * 5 / 100;
            out.worn = (lasts - left).max(0) as u16;
        } else if one != two {
            return None;
        } else {
            out.count = 2.min(most(one.item));
        }
        for x in o.enchants.iter().filter(|x| curse(x)) {
            if !kept.iter().any(|k| k.0 == x.0) {
                kept.push(*x);
            }
        }
    } else if e.enchants.iter().all(curse) {
        return None;
    }
    kept.sort_unstable();
    if first == "enchanted_book" && kept.is_empty() {
        out = Stack { more: out.more, ..Stack::new(by_name(blocks, "book")?, out.count) };
    }
    let work = kept.iter().fold(0u16, |w, _| w * 2 + 1);
    let out = out.with(|e| (e.enchants, e.work) = (kept, work));
    Some((out, worth))
}

/// `SmithingMenu`: template, base and addition.
pub fn forge(g: &[Stack], blocks: &Blocks) -> Option<Stack> {
    if g[1].empty() {
        return None;
    }
    let n: Vec<String> = g[..3].iter().map(|s| if s.empty() { String::new() } else { name(blocks, s.item) }).collect();
    let f = wares::book().forges.iter().find(|f| f.template == n[0] && f.base.contains(&n[1]) && f.addition.contains(&n[2]))?;
    match &f.makes {
        Ok(to) => Some(Stack { more: g[1].more, worn: g[1].worn, ..Stack::new(by_name(blocks, to)?, 1) }),
        Err(pattern) => {
            let material = g[2].info()?.trims.checked_sub(1)?;
            let new = Some((material, *pattern));
            (g[1].more.get().trim != new).then(|| Stack { count: 1, ..g[1] }.with(|e| e.trim = new))
        }
    }
}

/// The patterns a loom offers for what lies in it.
pub fn weaves(g: &[Stack]) -> Vec<u8> {
    if g[0].empty() || g[1].empty() || g[0].more.get().layers.len() >= 6 {
        return Vec::new();
    }
    if g[2].empty() { wares::lists().loom.clone() } else { g[2].info().map_or_else(Vec::new, |i| i.layers.clone()) }
}
pub fn weave(g: &[Stack], pattern: u8, blocks: &Blocks) -> Option<Stack> {
    let color = dye(&name(blocks, g[1].item))?;
    Some(Stack { count: 1, ..g[0] }.with(|e| e.layers.push((pattern, color))))
}
/// `CartographyTableMenu`: wider with paper, twice with an empty map, for good with glass.
pub fn chart(g: &[Stack], blocks: &Blocks, scale: u8, locked: bool) -> Option<Stack> {
    if g[0].name() != "filled_map" || g[1].empty() {
        return None;
    }
    match name(blocks, g[1].item).as_str() {
        "paper" if !locked && scale < 4 => Some(Stack { count: 1, ..g[0] }.with(|e| e.kept[0] = 1)),
        "glass_pane" if !locked => Some(Stack { count: 1, ..g[0] }.with(|e| e.kept[0] = 2)),
        "map" => Some(Stack { count: 2, ..g[0] }),
        _ => None,
    }
}

/// How much of a bundle a thing takes, in 64ths (`BundleContents.getWeight`).
pub fn weight(s: &Stack) -> u32 {
    if s.name().ends_with("bundle") {
        return 4 + load(s);
    }
    if !s.more.get().inside.is_empty() && s.info().is_some_and(|i| i.name.ends_with("beehive") || i.name == "bee_nest") {
        return 64;
    }
    64 / most(s.item).max(1) as u32
}
pub fn load(bundle: &Stack) -> u32 {
    bundle.more.get().inside.iter().map(|i| weight(&i.1) * i.1.count as u32).sum()
}
/// Puts as much of `s` into a bundle as fits.
pub fn stow(bundle: &mut Stack, s: &mut Stack) -> bool {
    if s.empty() || s.info().is_some_and(|i| i.name.ends_with("shulker_box")) {
        return false;
    }
    let n = ((64u32.saturating_sub(load(bundle))) / weight(s).max(1)).min(s.count as u32) as u8;
    if n == 0 {
        return false;
    }
    let one = s.take(n);
    *bundle = bundle.with(|e| {
        let mut l: Vec<Stack> = e.inside.iter().map(|i| i.1).collect();
        // Onto its like, which comes to the top.
        let mut new = one;
        if let Some(i) = l.iter().position(|o| o.like(&one)) {
            let old = l.remove(i);
            new.count = new.count.saturating_add(old.count);
        }
        l.insert(0, new);
        e.inside = l.into_iter().enumerate().map(|(i, s)| (i as u8, s)).collect();
    });
    true
}
/// Takes out the thing on top, or the `at`th.
pub fn unstow(bundle: &mut Stack, at: usize) -> Option<Stack> {
    let e = bundle.more.get();
    let s = e.inside.get(at)?.1;
    *bundle = bundle.with(|e| {
        e.inside.remove(at);
        e.inside.iter_mut().enumerate().for_each(|(i, s)| s.0 = i as u8);
    });
    let m = items::most(s.item);
    if s.count > m {
        let mut rest = Stack { count: s.count - m, ..s };
        stow(bundle, &mut rest);
        return Some(Stack { count: m, ..s });
    }
    Some(s)
}
