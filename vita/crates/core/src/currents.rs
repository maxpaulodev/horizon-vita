//! What a thing is in, and where that carries it (`EntityFluidInteraction`): for boats, mobs and what lies about. The
//! player's body has the engine's own, which also looks from its eyes.
use crate::player::Ground;
use horizon_core::geometry::Direction;
use horizon_core::position::BlockPos;
use horizon_world::fluid::{FluidHeightWorld, FluidKind, FluidState};
use horizon_world::fluid_flow::{FluidFlowWorld, flow_at};
use std::convert::Infallible;

/// The liquid of a place, as the engine has it.
pub fn state(g: &(impl Ground + ?Sized), p: BlockPos) -> FluidState {
    g.liquid(p.x, p.y, p.z).map_or(FluidState::EMPTY, |l| {
        let kind = match (l.lava, l.amount >= 8 && !l.falling) {
            (false, true) => FluidKind::Water,
            (false, false) => FluidKind::FlowingWater,
            (true, true) => FluidKind::Lava,
            (true, false) => FluidKind::FlowingLava,
        };
        FluidState::new(kind, l.amount, l.falling)
    })
}
/// Whether a block fills its whole place.
pub fn full(g: &(impl Ground + ?Sized), p: BlockPos) -> bool {
    let mut full = false;
    g.boxes(p.x, p.y, p.z, &mut |b| full |= b == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    full
}

struct Waters<'a, G: ?Sized>(&'a G);
impl<G: Ground + ?Sized> FluidHeightWorld for Waters<'_, G> {
    type Error = Infallible;
    fn fluid(&mut self, [x, y, z]: [i32; 3]) -> Result<FluidState, Infallible> {
        Ok(state(self.0, BlockPos::new(x, y, z)))
    }
    fn sturdy_down(&mut self, [x, y, z]: [i32; 3]) -> Result<bool, Infallible> {
        Ok(full(self.0, BlockPos::new(x, y, z)))
    }
}
impl<G: Ground + ?Sized> FluidFlowWorld for Waters<'_, G> {
    type Error = Infallible;
    type Block = BlockPos;
    fn fluid(&mut self, p: BlockPos) -> Result<FluidState, Infallible> {
        Ok(state(self.0, p))
    }
    fn block(&mut self, p: BlockPos) -> Result<BlockPos, Infallible> {
        Ok(p)
    }
    fn blocks_fluid_flow(&self, p: BlockPos) -> bool {
        full(self.0, p)
    }
    fn is_ice_class(&self, p: BlockPos) -> bool {
        // Nothing else is as smooth.
        self.0.feel(p.x, p.y, p.z).friction > 0.9
    }
    fn is_face_sturdy(&mut self, p: BlockPos, _: BlockPos, _: Direction) -> Result<bool, Infallible> {
        Ok(full(self.0, p))
    }
}

/// How deep something is in water and in lava, and what their currents add to its speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bath {
    pub water: f64,
    pub lava: f64,
    pub by: [f64; 3],
}
/// `EntityFluidInteraction.update` for a box that stands at `at`, `size` wide and high, going at `velocity`.
pub fn bath(g: &(impl Ground + ?Sized), at: [f64; 3], size: [f32; 2], velocity: [f64; 3]) -> Bath {
    let mut out = Bath::default();
    let r = size[0] as f64 / 2.0 - 1e-3;
    let (lo, hi) = ([at[0] - r, at[1] + 1e-3, at[2] - r], [at[0] + r, at[1] + size[1] as f64 - 1e-3, at[2] + r]);
    let (a, b) = (lo.map(|v| v.floor() as i32), hi.map(|v| v.ceil() as i32 - 1));
    let mut sums = [[0.0f64; 3]; 2];
    for x in a[0]..=b[0] {
        for y in a[1]..=b[1] {
            for z in a[2]..=b[2] {
                let Some(l) = g.liquid(x, y, z) else { continue };
                let p = BlockPos::new(x, y, z);
                let s = state(g, p);
                let top = y as f64 + s.height_at(&mut Waters(g), [x, y, z]).unwrap_or(0.0) as f64;
                if top < lo[1] {
                    continue;
                }
                let deep = if l.lava { &mut out.lava } else { &mut out.water };
                *deep = deep.max(top - at[1]);
                let k = if *deep < 0.4 { *deep } else { 1.0 };
                let f = flow_at(&mut Waters(g), s, p).unwrap_or(horizon_core::geometry::Vec3::ZERO);
                let sum = &mut sums[l.lava as usize];
                *sum = [sum[0] + f.x * k, sum[1] + f.y * k, sum[2] + f.z * k];
            }
        }
    }
    let long = |v: [f64; 3]| v.iter().map(|c| c * c).sum::<f64>().sqrt();
    for (s, scale) in sums.into_iter().zip([0.014, 0.007 / 3.0]) {
        let l = long(s);
        if l * l >= 1e-5 {
            (0..3).for_each(|i| out.by[i] += s[i] / l * scale);
        }
    }
    // What hardly moves is moved on.
    let l = long(out.by);
    if (velocity[0] + out.by[0]).powi(2) + (velocity[2] + out.by[2]).powi(2) < 9e-6 && l > 1e-5 && l < 0.0045 {
        out.by = out.by.map(|v| v / l * 0.0045);
    }
    out
}
