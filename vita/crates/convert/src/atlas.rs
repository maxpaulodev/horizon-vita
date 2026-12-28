//! Packs 16×16 textures into the atlas, each with its edge repeated around it.
use horizon_vita_core::format::{CELL, GUTTER, Moving};
use std::collections::HashMap;

pub type Texture = [[u8; 4]; 256];

#[derive(Default)]
pub struct Atlas {
    names: HashMap<String, u16>,
    pub tiles: Vec<Texture>,
    pub moving: Vec<Moving>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alpha {
    Opaque,
    Holes,
    Blended,
}

impl Atlas {
    /// The tile called `name`, made on first use.
    pub fn tile(&mut self, name: &str, make: impl FnOnce() -> Texture) -> u16 {
        if let Some(&t) = self.names.get(name) {
            return t;
        }
        let t = self.tiles.len() as u16;
        self.tiles.push(make());
        self.names.insert(name.into(), t);
        t
    }
    /// Lets a tile move: its pictures, their order with the ticks each is seen, and whether they melt together.
    pub fn stir(&mut self, tile: u16, frames: &[Texture], steps: Vec<(u16, u16)>, blend: bool) {
        // One byte tells how many there are.
        if frames.len() > 1 && frames.len() < 256 && steps.len() < 256 && self.moving.len() < 255 {
            self.moving.push(Moving { tile, blend, steps, frames: frames.iter().flatten().flatten().copied().collect() });
        }
    }
    pub fn alpha(&self, tile: u16) -> Alpha {
        let t = &self.tiles[tile as usize];
        if t.iter().any(|p| (26..230).contains(&p[3])) {
            Alpha::Blended
        } else if t.iter().any(|p| p[3] < 230) {
            Alpha::Holes
        } else {
            Alpha::Opaque
        }
    }
    /// The atlas picture and its size: the smallest power of two that fits.
    pub fn image(&self) -> Result<(Vec<u8>, u32), String> {
        let mut size = 256;
        while (size / CELL).pow(2) < self.tiles.len() {
            size *= 2;
        }
        if size > 2048 {
            return Err(format!("{} textures do not fit a 2048 pixel atlas", self.tiles.len()));
        }
        let mut px = vec![0; size * size * 4];
        for (i, t) in self.tiles.iter().enumerate() {
            let (cx, cy) = (i % (size / CELL) * CELL, i / (size / CELL) * CELL);
            for y in 0..CELL {
                for x in 0..CELL {
                    let inner = |v: usize| (v as i32 - GUTTER as i32).clamp(0, 15) as usize;
                    px[((cy + y) * size + cx + x) * 4..][..4].copy_from_slice(&t[inner(y) * 16 + inner(x)]);
                }
            }
        }
        Ok((px, size as u32))
    }
}

/// A leaf texture without its holes, as Minecraft's fast leaves: far fewer faces, and no alpha test, which costs the
/// Vita's GPU its hidden surface removal.
pub fn fast_leaves(t: Texture) -> Texture {
    let solid: Vec<_> = t.iter().filter(|p| p[3] > 127).collect();
    let mean: [u32; 3] = std::array::from_fn(|c| solid.iter().map(|p| p[c] as u32).sum::<u32>() / solid.len().max(1) as u32);
    t.map(|p| if p[3] > 127 { [p[0], p[1], p[2], 255] } else { [(mean[0] * 2 / 5) as u8, (mean[1] * 2 / 5) as u8, (mean[2] * 2 / 5) as u8, 255] })
}
