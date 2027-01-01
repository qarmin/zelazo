//! The SIMD level `vello_cpu` rasterizes with. `fearless_simd`'s `mul_add` is a fused multiply-add at the AVX2, AVX-512
//! and NEON levels and a multiply followed by an add (two roundings) at SSE2, SSE4.2 and the scalar fallback, and
//! `vello_cpu`'s strip and blend code uses it, so the two families differ by a level in a few edge pixels (`EXTERNAL_DEPS.md`
//! `vello_cpu`). The reference renderings (screenshots, goldens, the CPU frames the GPU is compared with) use the unfused family, which every
//! `x86_64` and aarch64 machine and the 32-bit Arm scalar code can run, so the bytes are the same everywhere.

use vello_cpu::Level;

/// Which SIMD level the CPU renderer rasterizes with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SimdLevel {
    /// The fastest level without fused multiply-add: SSE4.2 (or SSE2) on `x86_64`, the scalar code elsewhere. The same
    /// bytes on every machine.
    #[default]
    Reference,
    /// The best level the machine has (AVX-512, AVX2, NEON): faster, but a few edge pixels differ by a level from the
    /// reference.
    Fastest,
    Scalar,
    #[cfg(target_arch = "x86_64")]
    Sse2,
    #[cfg(target_arch = "x86_64")]
    Sse4_2,
    #[cfg(target_arch = "x86_64")]
    Avx2,
    #[cfg(target_arch = "x86_64")]
    Avx512,
    #[cfg(target_arch = "aarch64")]
    Neon,
}

impl SimdLevel {
    /// Every concrete level this machine can run, for tests that compare them.
    pub fn supported() -> Vec<Self> {
        #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
        let best = Level::new();
        #[cfg_attr(not(any(target_arch = "x86_64", target_arch = "aarch64")), expect(unused_mut))]
        let mut levels = vec![Self::Scalar];
        #[cfg(target_arch = "x86_64")]
        {
            levels.extend(best.as_sse2().map(|_| Self::Sse2));
            levels.extend(best.as_sse4_2().map(|_| Self::Sse4_2));
            levels.extend(best.as_avx2().map(|_| Self::Avx2));
            levels.extend(best.as_avx512().map(|_| Self::Avx512));
        }
        #[cfg(target_arch = "aarch64")]
        levels.extend(best.as_neon().map(|_| Self::Neon));
        levels
    }

    /// Whether the level multiplies and adds in one rounding, which the reference does not.
    pub fn is_fused(self) -> bool {
        match self {
            Self::Reference | Self::Scalar => false,
            Self::Fastest => cfg!(any(target_arch = "aarch64", target_arch = "x86_64")) && Self::fastest_is_fused(),
            #[cfg(target_arch = "x86_64")]
            Self::Sse2 | Self::Sse4_2 => false,
            #[cfg(target_arch = "x86_64")]
            Self::Avx2 | Self::Avx512 => true,
            #[cfg(target_arch = "aarch64")]
            Self::Neon => true,
        }
    }

    fn fastest_is_fused() -> bool {
        let best = Level::new();
        #[cfg(target_arch = "x86_64")]
        if best.as_avx2().is_some() {
            return true;
        }
        #[cfg(target_arch = "aarch64")]
        if best.as_neon().is_some() {
            return true;
        }
        let _ = best;
        false
    }

    pub(crate) fn level(self) -> Level {
        let best = Level::new();
        match self {
            Self::Fastest => best,
            Self::Scalar => Level::fallback(),
            #[cfg(target_arch = "x86_64")]
            Self::Sse2 => best.as_sse2().map_or_else(Level::fallback, Level::Sse2),
            #[cfg(target_arch = "x86_64")]
            Self::Sse4_2 => best.as_sse4_2().map_or_else(Level::fallback, Level::Sse4_2),
            #[cfg(target_arch = "x86_64")]
            Self::Avx2 => best.as_avx2().map_or_else(Level::fallback, Level::Avx2),
            #[cfg(target_arch = "x86_64")]
            Self::Avx512 => best.as_avx512().map_or_else(Level::fallback, Level::Avx512),
            #[cfg(target_arch = "aarch64")]
            Self::Neon => best.as_neon().map_or_else(Level::fallback, Level::Neon),
            Self::Reference => Self::reference(best),
        }
    }

    fn reference(best: Level) -> Level {
        #[cfg(target_arch = "x86_64")]
        {
            if let Some(token) = best.as_sse4_2() {
                return Level::Sse4_2(token);
            }
            if let Some(token) = best.as_sse2() {
                return Level::Sse2(token);
            }
        }
        let _ = best;
        Level::fallback()
    }
}
