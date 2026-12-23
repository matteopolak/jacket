//! The x86-64 processor a plain `#run` describes: the one the program is built for, not the one
//! compiling it. `cpuid` and `xgetbv` answer from it, so compile-time code sees the same processor
//! on every machine. `#run,host` and a program `jaic -interp` runs ask the real one instead.
//!
//! The processor is the oldest one the target runs on, with what `llvm_options.target_system_cpu`
//! (`x86-64-v2` to `x86-64-v4`, or `native` for the compiling machine's) and
//! `target_system_features` (`+avx2,-fma`) add or take away. Another CPU name adds nothing.
use super::{Res, Trap};

// Feature bits of `cpuid`, as (leaf, register, bit).
const EBX: usize = 1;
const ECX: usize = 2;
const EDX: usize = 3;

/// The features a setting can name, with the bit that reports each.
const FEATURES: &[(&str, u32, usize, u32)] = &[
    ("sse3", 1, ECX, 0),
    ("pclmul", 1, ECX, 1),
    ("ssse3", 1, ECX, 9),
    ("fma", 1, ECX, 12),
    ("cx16", 1, ECX, 13),
    ("sse4.1", 1, ECX, 19),
    ("sse4.2", 1, ECX, 20),
    ("movbe", 1, ECX, 22),
    ("popcnt", 1, ECX, 23),
    ("aes", 1, ECX, 25),
    ("xsave", 1, ECX, 26),
    ("avx", 1, ECX, 28),
    ("f16c", 1, ECX, 29),
    ("rdrnd", 1, ECX, 30),
    ("bmi", 7, EBX, 3),
    ("avx2", 7, EBX, 5),
    ("bmi2", 7, EBX, 8),
    ("avx512f", 7, EBX, 16),
    ("avx512dq", 7, EBX, 17),
    ("rdseed", 7, EBX, 18),
    ("adx", 7, EBX, 19),
    ("avx512cd", 7, EBX, 28),
    ("sha", 7, EBX, 29),
    ("avx512bw", 7, EBX, 30),
    ("avx512vl", 7, EBX, 31),
    ("gfni", 7, ECX, 8),
    ("vaes", 7, ECX, 9),
    ("vpclmulqdq", 7, ECX, 10),
    ("lzcnt", 0x8000_0001, ECX, 5),
];

const V2: &[&str] = &["sse3", "ssse3", "cx16", "sse4.1", "sse4.2", "popcnt"];

const V3: &[&str] = &[
    "xsave", "avx", "avx2", "fma", "bmi", "bmi2", "f16c", "lzcnt", "movbe",
];

const V4: &[&str] = &["avx512f", "avx512bw", "avx512cd", "avx512dq", "avx512vl"];
/// What every Intel Mac has.
const APPLE: &[&str] = &["sse3", "ssse3", "cx16"];

/// An x86-64 processor as `cpuid` describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Processor {
    /// One bit for each entry of `FEATURES`.
    features: u64,
}

impl Processor {
    /// The processor of a build whose `target_system_cpu` is `cpu` and `target_system_features`
    /// is `features`, for an Apple system when `apple`. `None` for `native`: the real one.
    pub fn described(apple: bool, cpu: &str, features: &str) -> Option<Processor> {
        let mut processor = Processor::default();
        let mut levels: Vec<&[&str]> = Vec::new();

        match cpu {
            "native" => return None,
            "x86-64-v2" => levels.push(V2),
            "x86-64-v3" => levels.extend([V2, V3]),
            "x86-64-v4" => levels.extend([V2, V3, V4]),
            _ => {}
        }

        if apple {
            levels.push(APPLE);
        }

        for name in levels.into_iter().flatten() {
            processor.set(name, true);
        }

        for setting in features.split(',') {
            let setting = setting.trim();

            if let Some(name) = setting.strip_prefix('+') {
                processor.set(name, true);
            } else if let Some(name) = setting.strip_prefix('-') {
                processor.set(name, false);
            }
        }

        Some(processor)
    }

    fn set(&mut self, name: &str, on: bool) {
        if let Some(index) = FEATURES.iter().position(|f| f.0 == name) {
            if on {
                self.features |= 1 << index;
            } else {
                self.features &= !(1 << index);
            }
        }
    }

    fn has(&self, name: &str) -> bool {
        FEATURES
            .iter()
            .position(|f| f.0 == name)
            .is_some_and(|index| self.features & (1 << index) != 0)
    }

    /// `eax`, `ebx`, `ecx` and `edx` of `cpuid`.
    pub(super) fn cpuid(&self, leaf: u32, subleaf: u32) -> [u64; 4] {
        let mut registers = [0u32; 4];

        match leaf {
            0 => {
                // The highest leaf, then the vendor in `ebx`, `edx` and `ecx`.
                // "jaic", "rget" and "  ta", so `ebx`, `edx`, `ecx` read "jaic  target".
                registers = [7, 0x6369_616a, 0x7465_6772, 0x6174_2020];
            }
            // FPU, TSC, MSR, PAE, CX8, CMOV, MMX, FXSR, SSE and SSE2: every x86-64 processor.
            1 => {
                registers[EDX] = [0, 4, 5, 6, 8, 15, 23, 24, 25, 26]
                    .iter()
                    .fold(0, |bits, bit| bits | 1 << bit);

                // The system saves the registers of a processor that has them.
                if self.has("xsave") {
                    registers[ECX] |= 1 << 27;
                }
            }
            0x8000_0000 => registers[0] = 0x8000_0001,
            // LAHF, then SYSCALL, NX and long mode.
            0x8000_0001 => {
                registers[ECX] = 1;
                registers[EDX] = 1 << 11 | 1 << 20 | 1 << 29;
            }
            _ => {}
        }

        if subleaf == 0 || leaf != 7 {
            for (index, &(_, of, register, bit)) in FEATURES.iter().enumerate() {
                if of == leaf && self.features & (1 << index) != 0 {
                    registers[register] |= 1 << bit;
                }
            }
        }

        registers.map(u64::from)
    }

    /// `xgetbv` of register `index`, as (`edx`, `eax`).
    pub(super) fn xgetbv(&self, index: u32) -> Res<(u64, u64)> {
        if !self.has("xsave") {
            return Err(Trap::new(
                "XGETBV requires XSAVE, which the target's processor does not have",
            ));
        }

        if index != 0 {
            return Err(Trap::new("XGETBV index must be 0 at compile time"));
        }

        // x87 and SSE state, AVX state, then the three AVX-512 ones.
        let mut saved = 0b11;

        if self.has("avx") {
            saved |= 0b100;
        }

        if self.has("avx512f") {
            saved |= 0b1110_0000;
        }

        Ok((0, saved))
    }
}
