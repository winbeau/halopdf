//! Eight 32-bit words at a time, for combining bitmaps.

use core::ops::{BitAnd, BitOr, BitXor, BitXorAssign};
use fearless_simd::{Select, SimdBase, SimdInt};

pub(crate) use fearless_simd::{Level, Simd, dispatch};

pub(crate) const SIMD_WIDTH: usize = 8;

#[derive(Copy, Clone)]
#[repr(C, align(32))]
pub(crate) struct Mask32x8<S: Simd> {
    inner: fearless_simd::mask32x8<S>,
}

impl<S: Simd> Mask32x8<S> {
    #[inline(always)]
    pub(crate) fn select(self, if_true: U32x8<S>, if_false: U32x8<S>) -> U32x8<S> {
        U32x8 { inner: self.inner.select(if_true.inner, if_false.inner) }
    }
}

#[derive(Copy, Clone)]
#[repr(C, align(32))]
pub(crate) struct U32x8<S: Simd> {
    inner: fearless_simd::u32x8<S>,
}

impl<S: Simd> U32x8<S> {
    #[inline(always)]
    pub(crate) fn from_slice(simd: S, slice: &[u32]) -> Self {
        Self { inner: fearless_simd::u32x8::from_slice(simd, &slice[..SIMD_WIDTH]) }
    }

    #[inline(always)]
    pub(crate) fn splat(simd: S, val: u32) -> Self {
        Self { inner: fearless_simd::u32x8::splat(simd, val) }
    }

    #[inline(always)]
    pub(crate) fn store(self, slice: &mut [u32]) {
        self.inner.store_slice(&mut slice[..SIMD_WIDTH]);
    }

    #[inline(always)]
    pub(crate) fn simd_gt(self, other: Self) -> Mask32x8<S> {
        Mask32x8 { inner: self.inner.simd_gt(other.inner) }
    }
}

impl<S: Simd> BitAnd for U32x8<S> {
    type Output = Self;
    #[inline(always)]
    fn bitand(self, rhs: Self) -> Self {
        Self { inner: self.inner & rhs.inner }
    }
}

impl<S: Simd> BitOr for U32x8<S> {
    type Output = Self;
    #[inline(always)]
    fn bitor(self, rhs: Self) -> Self {
        Self { inner: self.inner | rhs.inner }
    }
}

impl<S: Simd> BitXor for U32x8<S> {
    type Output = Self;
    #[inline(always)]
    fn bitxor(self, rhs: Self) -> Self {
        Self { inner: self.inner ^ rhs.inner }
    }
}

impl<S: Simd> BitXorAssign for U32x8<S> {
    #[inline(always)]
    fn bitxor_assign(&mut self, rhs: Self) {
        self.inner = self.inner ^ rhs.inner;
    }
}
