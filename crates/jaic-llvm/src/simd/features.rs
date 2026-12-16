//! Target features: which vector instruction sets the machine being compiled for has.
//!
//! LLVM's C API cannot say which features a named CPU implies (`-cpu skylake`): it only
//! reports the feature string it was given, and `LLVMGetHostCPUFeatures` for the build machine.
//! So the set is resolved here in three steps:
//!
//! 1. the CPU name gives a starting set (`cpu_features`, the one table in this file, keyed by
//!    the LLVM CPU names and listing only the features this module names);
//! 2. each `+x` of the feature string adds `x` and everything `x` implies (`avx2` brings
//!    `avx`, `sse4.2`, ... as LLVM does);
//! 3. each `-x` removes `x` and everything that implies `x`.
//!
//! `"native"` needs no table: its feature string is the host's complete list, applied on top.

use jaic::abi::Arch;

/// One vector instruction set extension, named as LLVM names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Feature {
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
pub(crate) enum Family {
    X86,
    Aarch64,
    Wasm,
    /// A CPU with no vector feature the compiler names (s390x).
    Other,
}

impl Family {
    pub(crate) fn of(arch: Arch) -> Family {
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
    pub(crate) fn name(self) -> &'static str {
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

    pub(crate) fn family(self) -> Family {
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
pub(crate) struct FeatureSet(u32);

impl FeatureSet {
    pub(crate) fn has(self, f: Feature) -> bool {
        self.0 & (1 << f as u8) != 0
    }

    /// `f` and everything it implies.
    fn enable(&mut self, f: Feature) {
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
    fn apply(&mut self, family: Family, features: &str) {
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

/// What the target machine has: its architecture family and vector features.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub family: Family,
    pub features: FeatureSet,
    /// Whether the target stores a multi-byte value with its most significant byte first, so a
    /// `<N x i1>` bitcast to `iN` puts lane 0 in the top bit.
    pub big_endian: bool,
}

impl Target {
    /// The features of `arch` with `cpu` (LLVM's `-mcpu` name, empty for the default) and the
    /// LLVM feature string `features` (`+avx2,-sse4.1`).
    pub(crate) fn resolve(arch: Arch, cpu: &str, features: &str) -> Target {
        let family = Family::of(arch);
        let mut set = FeatureSet::default();

        for &f in cpu_features(family, cpu) {
            set.enable(f);
        }

        if family == Family::X86 && x86_cpu_has_sha(cpu) {
            set.enable(Feature::Sha);
        }

        // The Apple cores from the M1 have the SHA-512 and SHA-3 instructions, and so SHA-256.
        if family == Family::Aarch64 && cpu.starts_with("apple-m") {
            set.enable(Feature::Sha3);
        }

        set.apply(family, features);

        Target {
            family,
            features: set,
            big_endian: matches!(arch, Arch::S390x | Arch::PowerPc64),
        }
    }

    /// This machine with the items of the LLVM feature string `extra` (`+sha`, `-avx2`) applied,
    /// as for a function declared `#target_features`.
    pub(crate) fn extended(mut self, extra: &str) -> Target {
        self.features.apply(self.family, extra);
        self
    }

    pub(crate) fn has(self, f: Feature) -> bool {
        self.features.has(f)
    }
}

/// The feature names `#target_features` accepts per architecture family; LLVM would print a
/// warning for a name its target does not know, so other names are dropped.
fn known_extra(family: Family, name: &str) -> bool {
    const X86: &[&str] = &[
        "sse2",
        "ssse3",
        "sse4.1",
        "sse4.2",
        "popcnt",
        "avx",
        "avx2",
        "fma",
        "f16c",
        "bmi",
        "bmi2",
        "lzcnt",
        "pclmul",
        "aes",
        "gfni",
        "sha",
        "avx512f",
        "avx512bw",
        "avx512vl",
        "avx512dq",
        "avx512cd",
        "avx512vbmi",
        "avx512vbmi2",
        "avx512vnni",
        "avx512vpopcntdq",
    ];

    const AARCH64: &[&str] = &[
        "neon", "sve", "sve2", "crc", "aes", "sha2", "sha3", "dotprod", "i8mm", "bf16", "lse",
        "fp16",
    ];

    const WASM: &[&str] = &["simd128", "relaxed-simd"];
    match family {
        Family::X86 => X86,
        Family::Aarch64 => AARCH64,
        Family::Wasm => WASM,
        Family::Other => &[],
    }
    .contains(&name)
}

/// The feature string for a function declared `#target_features "extra"` in a build whose
/// target machine has `base`: `base` followed by `+x` for each name of `extra` this
/// architecture has (a leading `+` or `-` is kept). `None` when nothing applies, so the
/// function keeps the machine's features.
pub(crate) fn function_features(arch: Arch, base: &str, extra: &str) -> Option<String> {
    let family = Family::of(arch);
    let mut all = base.to_string();
    let mut any = false;

    for item in extra.split(',').map(str::trim) {
        let (sign, name) = match item.as_bytes().first() {
            Some(b'+' | b'-') => (&item[..1], &item[1..]),
            _ => ("+", item),
        };

        if !known_extra(family, name) {
            continue;
        }

        if !all.is_empty() {
            all.push(',');
        }

        all.push_str(sign);
        all.push_str(name);
        any = true;
    }

    any.then_some(all)
}

/// Whether the LLVM x86 CPU `cpu` has the SHA extensions (the Atom line from Goldmont, Ice Lake
/// and later Intel cores, and Zen). `native` needs no entry: its feature string lists `+sha`.
fn x86_cpu_has_sha(cpu: &str) -> bool {
    let cpu = cpu.to_ascii_lowercase();

    cpu.starts_with("znver")
        || [
            "goldmont",
            "goldmont-plus",
            "tremont",
            "gracemont",
            "cannonlake",
            "icelake-client",
            "icelake-server",
            "tigerlake",
            "rocketlake",
            "sapphirerapids",
            "emeraldrapids",
            "graniterapids",
            "graniterapids-d",
            "diamondrapids",
            "alderlake",
            "raptorlake",
            "meteorlake",
            "arrowlake",
            "arrowlake-s",
            "lunarlake",
            "pantherlake",
            "sierraforest",
            "grandridge",
            "clearwaterforest",
        ]
        .contains(&cpu.as_str())
}

/// The vector features a named CPU has, beyond the architecture's baseline (SSE2 on x86-64,
/// NEON on aarch64, nothing on wasm). Only the features this module names are listed. An
/// unknown name gets the baseline: code for it stays correct, just not the fastest.
fn cpu_features(family: Family, cpu: &str) -> &'static [Feature] {
    use Feature::{
        Avx, Avx2, Avx512bw, Avx512f, Avx512vbmi, Neon, Simd128, Sse2, Sse41, Sse42, Ssse3, Sve,
        Sve2,
    };

    match family {
        Family::X86 => {
            let cpu = cpu.to_ascii_lowercase();
            let is = |names: &[&str]| names.contains(&cpu.as_str());

            if is(&[
                "icelake-client",
                "icelake-server",
                "tigerlake",
                "rocketlake",
                "sapphirerapids",
                "emeraldrapids",
                "graniterapids",
                "graniterapids-d",
                "cannonlake",
                "znver4",
                "znver5",
                "diamondrapids",
            ]) {
                &[Avx512vbmi]
            } else if is(&[
                "skylake-avx512",
                "skx",
                "cascadelake",
                "cooperlake",
                "x86-64-v4",
            ]) {
                &[Avx512bw]
            } else if is(&["knl", "knm"]) {
                &[Avx512f]
            } else if is(&[
                "haswell",
                "core-avx2",
                "broadwell",
                "skylake",
                "x86-64-v3",
                "bdver4",
                "alderlake",
                "raptorlake",
                "meteorlake",
                "arrowlake",
                "arrowlake-s",
                "lunarlake",
                "pantherlake",
                "gracemont",
                "sierraforest",
                "grandridge",
                "clearwaterforest",
            ]) || cpu.starts_with("znver")
            {
                &[Avx2]
            } else if is(&[
                "sandybridge",
                "corei7-avx",
                "ivybridge",
                "core-avx-i",
                "bdver1",
                "bdver2",
                "bdver3",
                "btver2",
            ]) {
                &[Avx]
            } else if is(&[
                "nehalem",
                "corei7",
                "westmere",
                "silvermont",
                "slm",
                "goldmont",
                "goldmont-plus",
                "tremont",
                "x86-64-v2",
            ]) {
                &[Sse42]
            } else if is(&["penryn", "core2-45nm"]) {
                &[Sse41]
            } else if is(&["core2", "bonnell", "atom", "btver1"]) {
                // Also the macOS x86-64 baseline (`baseline_cpu`): every Intel Mac has SSSE3.
                &[Ssse3]
            } else {
                // x86-64, x86-64-v1, generic, the empty name, and the CPUs older than SSSE3
                // (pentium*, i386.., k6, k8, opteron, athlon, amdfam10, barcelona, nocona,
                // prescott, yonah), which share the baseline.
                &[Sse2]
            }
        }
        Family::Aarch64 => match cpu {
            "neoverse-n2" | "neoverse-v2" | "neoverse-v3" | "neoverse-v3ae" | "cortex-a510"
            | "cortex-a710" | "cortex-a715" | "cortex-a720" | "cortex-a520" | "cortex-x2"
            | "cortex-x3" | "cortex-x4" | "cortex-x925" => &[Neon, Sve2],
            "neoverse-v1" | "neoverse-512tvb" | "a64fx" => &[Neon, Sve],
            _ => &[Neon],
        },
        Family::Wasm => match cpu {
            "bleeding-edge" => &[Simd128],
            _ => &[],
        },
        Family::Other => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x86(cpu: &str, features: &str) -> Target {
        Target::resolve(Arch::X86_64, cpu, features)
    }

    #[test]
    fn function_features_extend_the_machines_and_skip_other_architectures() {
        let all = |arch, base, extra| function_features(arch, base, extra);

        assert_eq!(
            all(Arch::X86_64, "", "avx2, bmi2").as_deref(),
            Some("+avx2,+bmi2")
        );
        assert_eq!(
            all(Arch::X86_64, "+sse4.2", "avx2,-fma").as_deref(),
            Some("+sse4.2,+avx2,-fma")
        );
        // Names of another architecture are dropped, so LLVM never warns about them.
        assert_eq!(all(Arch::Aarch64, "", "avx2"), None);
        assert_eq!(all(Arch::X86_64, "", "sve,avx2").as_deref(), Some("+avx2"));
        assert_eq!(
            all(Arch::Wasm, "+bulk-memory", "simd128").as_deref(),
            Some("+bulk-memory,+simd128")
        );
        assert_eq!(all(Arch::X86_64, "", "nonsense"), None);
    }

    #[test]
    fn x86_baselines() {
        // The Linux/Windows baseline predates SSSE3; the macOS one (core2) has it.
        assert!(!x86("x86-64", "").has(Feature::Ssse3));
        assert!(x86("x86-64", "").has(Feature::Sse2));
        assert!(!x86("", "").has(Feature::Ssse3));
        assert!(x86("core2", "").has(Feature::Ssse3));
        assert!(!x86("core2", "").has(Feature::Sse41));
        assert!(!x86("core2", "").has(Feature::Avx2));
    }

    #[test]
    fn x86_named_cpus_imply_their_features() {
        let skylake = x86("skylake", "");

        assert!(skylake.has(Feature::Avx2) && skylake.has(Feature::Ssse3));
        assert!(!skylake.has(Feature::Avx512f));
        assert!(x86("znver3", "").has(Feature::Avx2));
        assert!(x86("skylake-avx512", "").has(Feature::Avx512bw));
        assert!(!x86("skylake-avx512", "").has(Feature::Avx512vbmi));
        assert!(x86("icelake-client", "").has(Feature::Avx512vbmi));
        assert!(!x86("sandybridge", "").has(Feature::Avx2));
        assert!(x86("sandybridge", "").has(Feature::Ssse3));
    }

    #[test]
    fn sha_extensions_come_from_the_cpu_or_the_feature_string() {
        assert!(!x86("x86-64", "").has(Feature::Sha));
        assert!(!x86("skylake", "").has(Feature::Sha));
        assert!(x86("znver2", "").has(Feature::Sha));
        assert!(x86("icelake-client", "").has(Feature::Sha));
        assert!(x86("goldmont", "").has(Feature::Sha));
        assert!(x86("x86-64", "+sha").has(Feature::Sha));
        assert!(!x86("znver2", "-sha").has(Feature::Sha));
        // A function's `#target_features` add to the machine's.
        assert!(x86("x86-64", "").extended("+sha").has(Feature::Sha));
        assert!(!x86("x86-64", "").extended("+sha,-sha").has(Feature::Sha));
        assert!(!Target::resolve(Arch::Aarch64, "", "+sha").has(Feature::Sha));

        let arm = |cpu, features| Target::resolve(Arch::Aarch64, cpu, features);

        assert!(!arm("generic", "").has(Feature::Sha2));
        assert!(
            arm("generic", "+sha2").has(Feature::Sha2)
                && !arm("generic", "+sha2").has(Feature::Sha3)
        );
        assert!(arm("generic", "+sha3").has(Feature::Sha2));
        assert!(arm("apple-m1", "").has(Feature::Sha3));
        assert!(!arm("apple-m1", "-sha2").has(Feature::Sha3));
        assert!(!x86("x86-64", "+sha2").has(Feature::Sha2));
    }

    #[test]
    fn feature_string_adds_with_implications() {
        let t = x86("x86-64", "+avx2");

        assert!(t.has(Feature::Avx2) && t.has(Feature::Ssse3) && t.has(Feature::Sse42));
        assert!(!t.has(Feature::Avx512f));
        assert!(x86("x86-64", "+sse4.1").has(Feature::Ssse3));
        assert!(x86("x86-64", "+avx512vbmi").has(Feature::Avx2));
        assert!(!x86("x86-64", "+bulk-memory,+nonsense").has(Feature::Ssse3));
    }

    #[test]
    fn feature_string_removes_dependents() {
        let t = x86("skylake", "-avx2");

        assert!(!t.has(Feature::Avx2) && t.has(Feature::Avx));
        // Removing a base feature removes everything built on it.
        let t = x86("icelake-client", "-ssse3");

        assert!(!t.has(Feature::Ssse3) && !t.has(Feature::Avx2) && !t.has(Feature::Avx512vbmi));
        assert!(t.has(Feature::Sse2));
        // Later items win, as in LLVM.
        assert!(!x86("x86-64", "+avx2,-avx2").has(Feature::Avx2));
        assert!(x86("x86-64", "-avx2,+avx2").has(Feature::Avx2));
    }

    #[test]
    fn host_style_feature_list_overrides_the_name() {
        // `native`: the host's CPU name plus its explicit list, which may be narrower.
        let t = x86("skylake", "+sse2,+ssse3,+sse4.1,+sse4.2,+avx,-avx2");

        assert!(t.has(Feature::Avx) && !t.has(Feature::Avx2));
    }

    #[test]
    fn features_of_other_families_are_ignored() {
        assert!(!x86("x86-64", "+neon,+simd128,+sve").has(Feature::Neon));
        let wasm = Target::resolve(Arch::Wasm, "generic", "+avx2");

        assert!(!wasm.has(Feature::Avx2));
    }

    #[test]
    fn aarch64() {
        let a = |cpu, f| Target::resolve(Arch::Aarch64, cpu, f);

        assert!(a("generic", "").has(Feature::Neon));
        assert!(a("apple-m1", "").has(Feature::Neon) && !a("apple-m1", "").has(Feature::Sve));
        assert!(a("generic", "+sve2").has(Feature::Sve));
        assert!(a("neoverse-v1", "").has(Feature::Sve) && !a("neoverse-v1", "").has(Feature::Sve2));
        assert!(a("neoverse-n2", "").has(Feature::Sve2));
        assert!(!a("neoverse-n2", "-sve").has(Feature::Sve2));
        assert!(!a("generic", "-neon").has(Feature::Neon));
        assert_eq!(
            Target::resolve(Arch::Win64Arm, "", "").family,
            Family::Aarch64
        );
    }

    #[test]
    fn wasm() {
        let w = |cpu, f| Target::resolve(Arch::Wasm, cpu, f);

        assert!(!w("generic", "+bulk-memory").has(Feature::Simd128));
        assert!(w("generic", "+simd128").has(Feature::Simd128));
        assert!(w("generic", "+relaxed-simd").has(Feature::Simd128));
        assert!(w("bleeding-edge", "").has(Feature::Simd128));
        assert!(!w("bleeding-edge", "-simd128").has(Feature::Simd128));
    }
}
