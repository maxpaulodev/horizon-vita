//! 32-bit ARM NEON backend (4×`f32`), for the PS Vita's Cortex-A9. Addition, subtraction, multiplication and
//! comparison give the scalar results except for denormals, which NEON takes for zero; division has no instruction
//! there and goes lane by lane.
//!
//! # Safety Invariant
//! - The module exists only where NEON is enabled for the whole build, so every intrinsic may be called.
//! - Every slice load/store asserts `len >= 4` before pointer dereference.
#![allow(unsafe_code)]

use core::arch::arm::*;

use crate::{Isa, Simd, private};

#[derive(Clone, Copy, Debug)]
pub struct NeonToken {
    _private: (),
}

impl private::Sealed for NeonToken {}

impl NeonToken {
    #[inline]
    pub fn try_new() -> Option<Self> {
        Some(Self { _private: () })
    }
}

/// The bytes of four table entries, from their numbers.
#[inline(always)]
fn entries(lut: &[uint8x8x4_t; 2], idx: uint32x4_t) -> float32x4_t {
    // SAFETY: NEON is enabled (module invariant). `vtbl4` and `vtbx4` leave out-of-range bytes alone.
    unsafe {
        let base = vshlq_n_u32::<2>(vandq_u32(idx, vdupq_n_u32(15)));
        let bytes = vaddq_u8(
            vreinterpretq_u8_u32(vmulq_u32(base, vdupq_n_u32(0x0101_0101))),
            vreinterpretq_u8_u32(vdupq_n_u32(0x0302_0100)),
        );
        let upper = vsubq_u8(bytes, vdupq_n_u8(32));
        let half = |low: uint8x8_t, high: uint8x8_t| vtbx4_u8(vtbl4_u8(lut[0], low), lut[1], high);
        vreinterpretq_f32_u8(vcombine_u8(
            half(vget_low_u8(bytes), vget_low_u8(upper)),
            half(vget_high_u8(bytes), vget_high_u8(upper)),
        ))
    }
}

impl Simd for NeonToken {
    const ISA: Isa = Isa::Neon;
    const F32_LANES: usize = 4;
    const HAS_FAST_LUT16: bool = true;

    type F32 = float32x4_t;
    type U32 = uint32x4_t;
    type Mask32 = uint32x4_t;
    /// All 16 `f32` entries (64 bytes) in two 32-byte tables for `vtbl4_u8`.
    type Lut16F32 = [uint8x8x4_t; 2];

    #[inline(always)]
    fn splat_f32(self, value: f32) -> float32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vdupq_n_f32(value) }
    }
    #[inline(always)]
    fn splat_u32(self, value: u32) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vdupq_n_u32(value) }
    }
    #[inline(always)]
    fn add_u32(self, a: uint32x4_t, b: uint32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vaddq_u32(a, b) }
    }
    #[inline(always)]
    fn add_mask_u32(self, acc: uint32x4_t, mask: uint32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant). A true lane is `-1`.
        unsafe { vsubq_u32(acc, mask) }
    }
    #[inline(always)]
    fn load_f32(self, slice: &[f32]) -> float32x4_t {
        assert!(slice.len() >= 4);
        // SAFETY: `slice` has at least 4 readable `f32` elements and `vld1q_f32` is unaligned.
        unsafe { vld1q_f32(slice.as_ptr()) }
    }
    #[inline(always)]
    fn load_repeat4_f32(self, slice: &[f32]) -> float32x4_t {
        self.splat_f32(slice[0])
    }
    #[inline(always)]
    fn load_repeat8_f32(self, slice: &[f32]) -> float32x4_t {
        self.splat_f32(slice[0])
    }
    #[inline(always)]
    fn store_f32(self, slice: &mut [f32], value: float32x4_t) {
        assert!(slice.len() >= 4);
        // SAFETY: `slice` has at least 4 writable `f32` elements and `vst1q_f32` is unaligned.
        unsafe { vst1q_f32(slice.as_mut_ptr(), value) }
    }
    #[inline(always)]
    fn add_f32(self, a: float32x4_t, b: float32x4_t) -> float32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vaddq_f32(a, b) }
    }
    #[inline(always)]
    fn sub_f32(self, a: float32x4_t, b: float32x4_t) -> float32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vsubq_f32(a, b) }
    }
    #[inline(always)]
    fn mul_f32(self, a: float32x4_t, b: float32x4_t) -> float32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vmulq_f32(a, b) }
    }
    #[inline(always)]
    fn div_f32(self, a: float32x4_t, b: float32x4_t) -> float32x4_t {
        // SAFETY: `float32x4_t` and `[f32; 4]` have the same size and no invalid values.
        unsafe {
            let (a, b): ([f32; 4], [f32; 4]) = (core::mem::transmute(a), core::mem::transmute(b));
            core::mem::transmute([a[0] / b[0], a[1] / b[1], a[2] / b[2], a[3] / b[3]])
        }
    }
    #[inline(always)]
    fn abs_f32(self, a: float32x4_t) -> float32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vabsq_f32(a) }
    }
    #[inline(always)]
    fn neg_f32(self, a: float32x4_t) -> float32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vnegq_f32(a) }
    }
    #[inline(always)]
    fn cmp_lt_f32(self, a: float32x4_t, b: float32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vcltq_f32(a, b) }
    }
    #[inline(always)]
    fn cmp_le_f32(self, a: float32x4_t, b: float32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vcleq_f32(a, b) }
    }
    #[inline(always)]
    fn cmp_gt_f32(self, a: float32x4_t, b: float32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vcgtq_f32(a, b) }
    }
    #[inline(always)]
    fn cmp_ge_f32(self, a: float32x4_t, b: float32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vcgeq_f32(a, b) }
    }
    #[inline(always)]
    fn cmp_eq_f32(self, a: float32x4_t, b: float32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vceqq_f32(a, b) }
    }
    #[inline(always)]
    fn mask_and(self, a: uint32x4_t, b: uint32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vandq_u32(a, b) }
    }
    #[inline(always)]
    fn mask_or(self, a: uint32x4_t, b: uint32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vorrq_u32(a, b) }
    }
    #[inline(always)]
    fn mask_not(self, a: uint32x4_t) -> uint32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vmvnq_u32(a) }
    }
    #[inline(always)]
    fn mask_bitmask(self, m: uint32x4_t) -> u32 {
        const WEIGHTS: [u32; 4] = [1, 2, 4, 8];
        // SAFETY: `WEIGHTS` has 4 `u32` elements; NEON is enabled (module invariant).
        unsafe {
            let bits = vandq_u32(m, vld1q_u32(WEIGHTS.as_ptr()));
            let two = vorr_u32(vget_low_u32(bits), vget_high_u32(bits));
            vget_lane_u32::<0>(vpadd_u32(two, two))
        }
    }
    #[inline(always)]
    fn mask_any(self, m: uint32x4_t) -> bool {
        // SAFETY: NEON is enabled (module invariant).
        unsafe {
            let two = vorr_u32(vget_low_u32(m), vget_high_u32(m));
            vget_lane_u32::<0>(vpmax_u32(two, two)) != 0
        }
    }
    #[inline(always)]
    fn mask_all(self, m: uint32x4_t) -> bool {
        // SAFETY: NEON is enabled (module invariant).
        unsafe {
            let two = vand_u32(vget_low_u32(m), vget_high_u32(m));
            vget_lane_u32::<0>(vpmin_u32(two, two)) != 0
        }
    }
    #[inline(always)]
    fn select_f32(
        self,
        mask: uint32x4_t,
        when_true: float32x4_t,
        when_false: float32x4_t,
    ) -> float32x4_t {
        // SAFETY: NEON is enabled (module invariant).
        unsafe { vbslq_f32(mask, when_true, when_false) }
    }
    #[inline(always)]
    fn prepare_lut16_f32(self, table: &[f32; 16]) -> [uint8x8x4_t; 2] {
        // SAFETY: `[f32; 16]` and two tables of four 8-byte vectors are both 64 bytes without invalid values.
        unsafe { core::mem::transmute(*table) }
    }
    #[inline(always)]
    fn lookup_lut16_u8(self, lut: &[uint8x8x4_t; 2], idx: &[u8]) -> float32x4_t {
        let four: [u8; 4] = idx[..4].try_into().unwrap();
        // SAFETY: NEON is enabled (module invariant).
        unsafe {
            let bytes = vreinterpret_u8_u32(vdup_n_u32(u32::from_le_bytes(four)));
            entries(lut, vmovl_u16(vget_low_u16(vmovl_u8(bytes))))
        }
    }
    #[inline(always)]
    fn lookup_lut16_u32(self, lut: &[uint8x8x4_t; 2], idx: uint32x4_t) -> float32x4_t {
        entries(lut, idx)
    }
}
