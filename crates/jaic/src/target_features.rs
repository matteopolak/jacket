//! The vector features of a machine or of a procedure, named as LLVM names them, and what each
//! implies. Every backend that asks whether a `#target_features` procedure may use an
//! instruction set asks here, so they agree.

use crate::abi::Arch;

/// One vector instruction set extension, named as LLVM names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Feature {
    Sse2,
    Ssse3,
    Sse41,
    Sse42,
    Avx,
    Avx2,
    Avx512f,
    Avx512bw,
    Avx512vbmi,
    /// The SHA-1 and SHA-256 instructions (`sha256rnds2`, ...).
    Sha,
    Neon,
    Sve,
    Sve2,
    /// The SHA-1 and SHA-256 instructions (`sha256h`, ...).
    Sha2,
    /// The SHA-512 and SHA-3 instructions (`sha512h`, ...).
    Sha3,
    Simd128,
    RelaxedSimd,
}

/// The architecture families with their own vector features.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    X86,
    Aarch64,
    Wasm,
    /// A CPU with no vector feature the compiler names (s390x).
    Other,
}

impl Family {
    pub fn of(arch: Arch) -> Family {
        match arch {
            Arch::X86_64 | Arch::Win64 | Arch::X86 => Family::X86,
            Arch::Aarch64 | Arch::Win64Arm => Family::Aarch64,
            Arch::Wasm => Family::Wasm,
            Arch::S390x | Arch::PowerPc64 | Arch::Arm32 | Arch::Avr => Family::Other,
        }
    }
}

impl Feature {
    const ALL: [Feature; 17] = [
        Feature::Sse2,
        Feature::Ssse3,
        Feature::Sse41,
        Feature::Sse42,
        Feature::Avx,
        Feature::Avx2,
        Feature::Avx512f,
        Feature::Avx512bw,
        Feature::Avx512vbmi,
        Feature::Sha,
        Feature::Neon,
        Feature::Sve,
        Feature::Sve2,
        Feature::Sha2,
        Feature::Sha3,
        Feature::Simd128,
        Feature::RelaxedSimd,
    ];

    /// The name in an LLVM feature string (`+avx2`).
    pub fn name(self) -> &'static str {
        match self {
            Feature::Sse2 => "sse2",
            Feature::Ssse3 => "ssse3",
            Feature::Sse41 => "sse4.1",
            Feature::Sse42 => "sse4.2",
            Feature::Avx => "avx",
            Feature::Avx2 => "avx2",
            Feature::Avx512f => "avx512f",
            Feature::Avx512bw => "avx512bw",
            Feature::Avx512vbmi => "avx512vbmi",
            Feature::Sha => "sha",
            Feature::Neon => "neon",
            Feature::Sve => "sve",
            Feature::Sve2 => "sve2",
            Feature::Sha2 => "sha2",
            Feature::Sha3 => "sha3",
            Feature::Simd128 => "simd128",
            Feature::RelaxedSimd => "relaxed-simd",
        }
    }

    pub fn family(self) -> Family {
        match self {
            Feature::Sse2
            | Feature::Ssse3
            | Feature::Sse41
            | Feature::Sse42
            | Feature::Avx
            | Feature::Avx2
            | Feature::Avx512f
            | Feature::Avx512bw
            | Feature::Avx512vbmi
            | Feature::Sha => Family::X86,
            Feature::Neon | Feature::Sve | Feature::Sve2 | Feature::Sha2 | Feature::Sha3 => {
                Family::Aarch64
            }
            Feature::Simd128 | Feature::RelaxedSimd => Family::Wasm,
        }
    }

    /// The feature this one requires (LLVM turns it on with this one).
    fn implies(self) -> Option<Feature> {
        match self {
            Feature::Ssse3 => Some(Feature::Sse2),
            Feature::Sse41 => Some(Feature::Ssse3),
            Feature::Sse42 => Some(Feature::Sse41),
            Feature::Avx => Some(Feature::Sse42),
            Feature::Avx2 => Some(Feature::Avx),
            Feature::Avx512f => Some(Feature::Avx2),
            Feature::Avx512bw => Some(Feature::Avx512f),
            Feature::Avx512vbmi => Some(Feature::Avx512bw),
            Feature::Sha => Some(Feature::Sse2),
            Feature::Sha3 => Some(Feature::Sha2),
            Feature::Sve2 => Some(Feature::Sve),
            Feature::RelaxedSimd => Some(Feature::Simd128),
            _ => None,
        }
    }

    fn from_name(name: &str) -> Option<Feature> {
        Feature::ALL.into_iter().find(|f| f.name() == name)
    }
}

/// A set of features of one family.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct FeatureSet(u32);

impl FeatureSet {
    pub fn has(self, f: Feature) -> bool {
        self.0 & (1 << f as u8) != 0
    }

    /// `f` and everything it implies.
    pub fn enable(&mut self, f: Feature) {
        let mut f = Some(f);

        while let Some(x) = f {
            self.0 |= 1 << x as u8;
            f = x.implies();
        }
    }

    /// `f` and everything that implies it.
    fn disable(&mut self, f: Feature) {
        self.0 &= !(1 << f as u8);

        for g in Feature::ALL {
            if self.has(g) && g.implies() == Some(f) {
                self.disable(g);
            }
        }
    }
}

impl FeatureSet {
    /// Applies each `+x` and `-x` of the LLVM feature string `features` of `family`, in order;
    /// names of other families and unknown names are skipped.
    pub fn apply(&mut self, family: Family, features: &str) {
        for item in features.split(',') {
            let item = item.trim();
            let (on, name) = match (item.strip_prefix('+'), item.strip_prefix('-')) {
                (Some(n), _) => (true, n),
                (_, Some(n)) => (false, n),
                _ => continue,
            };

            match Feature::from_name(name) {
                Some(f) if f.family() == family && on => self.enable(f),
                Some(f) if f.family() == family => self.disable(f),
                _ => {}
            }
        }
    }
}

impl FeatureSet {
    /// What a procedure of `arch` declared `#target_features features` may use beyond a
    /// baseline machine.
    pub fn declared(arch: Arch, features: Option<&str>) -> FeatureSet {
        let family = Family::of(arch);
        let mut set = FeatureSet::default();

        for item in features.unwrap_or_default().split(',').map(str::trim) {
            // A name without a sign turns the feature on, as LLVM's lowering reads it.
            let signed = if item.starts_with(['+', '-']) {
                item.to_string()
            } else {
                format!("+{item}")
            };

            set.apply(family, &signed);
        }

        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_procedure_gets_what_its_features_imply() {
        let avx2 = |arch, features| FeatureSet::declared(arch, features).has(Feature::Avx2);

        assert!(avx2(Arch::X86_64, Some("avx2")));
        assert!(avx2(Arch::Win64, Some("bmi2, +avx2")));
        assert!(avx2(Arch::X86_64, Some("avx512f")));
        assert!(!avx2(Arch::X86_64, Some("avx")));
        assert!(!avx2(Arch::X86_64, Some("avx2,-avx")));
        assert!(!avx2(Arch::Aarch64, Some("avx2")));
        assert!(!avx2(Arch::X86_64, None));
    }
}
