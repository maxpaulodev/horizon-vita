//! Which sections to draw: a walk from the camera through open sections, as Minecraft's cave culling does.
use crate::math::{Mat4, Vec3};
use crate::mesh::Links;
use crate::{DIRS, opposite};
use std::collections::VecDeque;

/// The planes of a camera-relative view-projection matrix; positive is inside.
pub struct Frustum([[f32; 4]; 5]);
impl Frustum {
    pub fn new(m: &Mat4) -> Self {
        let row = |r: usize| [m[r], m[4 + r], m[8 + r], m[12 + r]];
        let (x, y, z, w) = (row(0), row(1), row(2), row(3));
        let add = |a: [f32; 4], b: [f32; 4], s: f32| std::array::from_fn(|i| a[i] + b[i] * s);
        Self([add(w, x, 1.0), add(w, x, -1.0), add(w, y, 1.0), add(w, y, -1.0), add(w, z, 1.0)])
    }
    /// One that sees all around.
    pub fn everywhere() -> Self {
        Self([[0.0, 0.0, 0.0, 1.0]; 5])
    }
    /// Whether a box from `min`, `size` along each edge, may be in view.
    pub fn sees(&self, min: Vec3, size: f32) -> bool {
        self.meets(min, [size; 3])
    }
    pub fn meets(&self, min: Vec3, size: Vec3) -> bool {
        self.0.iter().all(|p| {
            let far = |i: usize| p[i] * (min[i] + if p[i] > 0.0 { size[i] } else { 0.0 });
            far(0) + far(1) + far(2) + p[3] >= 0.0
        })
    }
}

/// A section to draw. `faces` has a bit per opaque direction that can face the camera; bit 6 is always set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub faces: u8,
}

#[derive(Default)]
pub struct Culler {
    queue: VecDeque<([i32; 3], usize, u8)>,
    visited: Vec<bool>,
    pub seen: Vec<Seen>,
}

impl Culler {
    /// Forgets what lies wholly beyond `far` blocks across the land, where the haze hides everything.
    pub fn within(&mut self, eye: Vec3, far: f32) {
        self.seen.retain(|s| {
            let lo = corner([s.x, s.y, s.z], eye);
            let near = |v: f32| v.max(-v - 16.0).max(0.0);
            near(lo[0]).powi(2) + near(lo[2]).powi(2) < far * far
        });
    }

    /// Fills `self.seen`, nearest first. `links` gives a section's openings, or `None` where nothing is loaded.
    /// `sections` is the range of section heights; `radius` counts columns.
    pub fn run(&mut self, eye: Vec3, frustum: &Frustum, radius: i32, sections: (i32, i32), links: impl Fn(i32, i32, i32) -> Option<Links>) {
        let c = eye.map(|v| (v / 16.0).floor() as i32);
        let (w, h) = (2 * radius + 1, sections.1 - sections.0);
        self.visited.clear();
        self.visited.resize((w * w * h) as usize, false);
        self.queue.clear();
        self.seen.clear();
        let slot = |p: [i32; 3]| {
            let (x, y, z) = (p[0] - c[0] + radius, p[1] - sections.0, p[2] - c[2] + radius);
            ((0..w).contains(&x) && (0..w).contains(&z) && (0..h).contains(&y)).then(|| ((y * w + z) * w + x) as usize)
        };
        if let Some(i) = slot(c) {
            self.visited[i] = true;
            self.queue.push_back((c, 6, 0));
        } else {
            // Above or below the world: start from every section of the layer it can see.
            let y = if c[1] < sections.0 { sections.0 } else { sections.1 - 1 };
            let mut all: Vec<_> = (0..w * w).map(|i| [c[0] + i % w - radius, y, c[2] + i / w - radius]).collect();
            all.sort_by_key(|p| (p[0] - c[0]).pow(2) + (p[2] - c[2]).pow(2));
            for p in all {
                if frustum.sees(corner(p, eye), 16.0) {
                    self.visited[slot(p).unwrap()] = true;
                    self.queue.push_back((p, 6, 0));
                }
            }
        }
        while let Some((p, from, went)) = self.queue.pop_front() {
            let Some(open) = links(p[0], p[1], p[2]) else { continue };
            let lo = corner(p, eye);
            let faces = (0..6).filter(|&d| faces_eye(d, lo)).fold(1 << 6, |m, d| m | 1 << d);
            self.seen.push(Seen { x: p[0], y: p[1], z: p[2], faces });
            for (d, step) in DIRS.iter().enumerate() {
                // Sight never turns back on itself.
                if went >> opposite(d) & 1 != 0 || (from < 6 && !open.connects(from, d)) {
                    continue;
                }
                let n = [p[0] + step[0], p[1] + step[1], p[2] + step[2]];
                let Some(i) = slot(n) else { continue };
                if !self.visited[i] && frustum.sees(corner(n, eye), 16.0) {
                    self.visited[i] = true;
                    self.queue.push_back((n, opposite(d), went | 1 << d));
                }
            }
        }
    }
}

/// A section's lowest corner from the eye.
pub fn corner(p: [i32; 3], eye: Vec3) -> Vec3 {
    std::array::from_fn(|i| (p[i] * 16) as f32 - eye[i])
}

/// Whether any quad facing `d` in a section whose corner is `lo` from the eye can show its front.
fn faces_eye(d: usize, lo: Vec3) -> bool {
    match d {
        0 => lo[1] + 16.0 > 0.0,
        1 => lo[1] < 0.0,
        2 => lo[2] + 16.0 > 0.0,
        3 => lo[2] < 0.0,
        4 => lo[0] + 16.0 > 0.0,
        _ => lo[0] < 0.0,
    }
}

/// The sections of [`Culler::seen`] in a form that is asked by place: what stands in none of them is not drawn, as
/// `LevelRenderer.isSectionCompiledAndVisible` has it.
#[derive(Default)]
pub struct Open {
    from: [i32; 3],
    size: [i32; 3],
    bits: Vec<u64>,
}
impl Open {
    pub fn fill(&mut self, seen: &[Seen]) {
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        for s in seen {
            for (i, v) in [s.x, s.y, s.z].into_iter().enumerate() {
                (lo[i], hi[i]) = (lo[i].min(v), hi[i].max(v));
            }
        }
        self.bits.clear();
        self.size = if seen.is_empty() { [0; 3] } else { std::array::from_fn(|i| hi[i] - lo[i] + 1) };
        self.from = lo;
        self.bits.resize((self.size.iter().product::<i32>() as usize).div_ceil(64), 0);
        for s in seen {
            if let Some(i) = self.slot([s.x, s.y, s.z]) {
                self.bits[i / 64] |= 1 << (i % 64);
            }
        }
    }
    fn slot(&self, p: [i32; 3]) -> Option<usize> {
        let d: [i32; 3] = std::array::from_fn(|i| p[i].wrapping_sub(self.from[i]));
        (0..3).all(|i| (0..self.size[i]).contains(&d[i])).then(|| ((d[1] * self.size[2] + d[2]) * self.size[0] + d[0]) as usize)
    }
    /// Whether anything within `far` of a place may be seen.
    pub fn near(&self, at: [f64; 3], far: f64) -> bool {
        let cell = |v: f64| (v / 16.0).floor() as i32;
        let (lo, hi) = (at.map(|v| cell(v - far)), at.map(|v| cell(v + far)));
        (lo[1]..=hi[1]).any(|y| (lo[2]..=hi[2]).any(|z| (lo[0]..=hi[0]).any(|x| self.slot([x, y, z]).is_some_and(|i| self.bits[i / 64] >> (i % 64) & 1 != 0))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_the_haze_hides_is_left_out() {
        let at = |x, z| Seen { x, y: 0, z, faces: 64 };
        let mut c = Culler { seen: vec![at(0, 0), at(7, 0), at(8, 0), at(-8, 0), at(-9, 0), at(6, 6)], ..Default::default() };
        // From the middle of a section: those that begin 120 away or more, or lie as far across a corner.
        c.within([8.0, 200.0, 8.0], 119.0);
        assert_eq!(c.seen, [at(0, 0), at(7, 0)]);
    }
    use crate::math::*;
    fn run(eye: Vec3, yaw: f32, links: impl Fn(i32, i32, i32) -> Option<Links>) -> Vec<Seen> {
        let m = mul(&perspective(1.2, 960.0 / 544.0, 0.05, 200.0), &view(yaw, 0.0));
        let mut c = Culler::default();
        c.run(eye, &Frustum::new(&m), 5, (-4, 20), links);
        c.seen
    }
    #[test]
    fn looks_only_ahead() {
        let seen = run([8.0, 70.0, 8.0], 0.0, |_, _, _| Some(Links(!0)));
        assert!(seen.iter().any(|s| s.z == 5) && seen.iter().all(|s| s.z >= -1));
        assert_eq!((seen[0].x, seen[0].y, seen[0].z), (0, 4, 0));
        // Straight ahead, only the faces that look back at the camera.
        let s = seen.iter().find(|s| (s.x, s.y, s.z) == (0, 4, 5)).unwrap();
        assert!(s.faces >> 2 & 1 == 1 && s.faces >> 3 & 1 == 0);
    }
    #[test]
    fn a_solid_layer_hides_what_is_behind_it() {
        let seen = run([8.0, 70.0, 8.0], 0.0, |_, _, z| Some(Links(if z == 2 { 0 } else { !0 })));
        assert!(seen.iter().any(|s| s.z == 2) && seen.iter().all(|s| s.z <= 2));
    }
    #[test]
    fn sees_the_ground_from_above_the_world() {
        let m = mul(&perspective(1.2, 1.7, 0.05, 400.0), &view(0.0, 1.5));
        let mut c = Culler::default();
        c.run([8.0, 330.0, 8.0], &Frustum::new(&m), 5, (-4, 20), |_, _, _| Some(Links(!0)));
        assert!(c.seen.iter().any(|s| s.y == 4));
    }
    #[test]
    fn what_stands_in_a_closed_section_is_not_seen() {
        // Only the camera's own row of sections is open.
        let seen = run([8.0, 70.0, 8.0], 0.0, |x, y, _| Some(Links(if x == 0 && y == 4 { !0 } else { 0 })));
        let mut open = Open::default();
        open.fill(&seen);
        assert!(open.near([8.0, 70.0, 50.0], 1.0));
        assert!(!open.near([8.0, 30.0, 50.0], 1.0) && open.near([8.0, 30.0, 50.0], 40.0));
    }
}
