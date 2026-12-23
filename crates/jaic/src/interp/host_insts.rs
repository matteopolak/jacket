//! Architectural host instructions (`rdtsc`, `cpuid`, `xgetbv`, ...) run for the program,
//! separated from portable scheduler hints and compiler API hooks.
// Machine instructions (inline assembly) run for the program.
#![allow(unsafe_code)]
use super::{Res, Trap};

#[cfg(not(target_arch = "x86_64"))]
const NEEDS_X86: &str = "x86 architectural instruction requires an x86-64 interpreter host";

/// `rdtsc`, or `rdtscp` with its processor id in the second place. A processor that has no
/// `rdtscp`, as some virtual machines, reads `rdtsc`; a host that is not x86-64 reads its own
/// clock. Both name processor 0.
pub(super) fn timestamp(aux: bool) -> (u64, u64) {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::__cpuid_count;

        if aux
            && __cpuid_count(0x8000_0000, 0).eax >= 0x8000_0001
            && __cpuid_count(0x8000_0001, 0).edx & (1 << 27) != 0
        {
            let hi: u32;
            let lo: u32;
            let processor: u32;

            // SAFETY: CPUID establishes instruction support. No process memory is read.
            unsafe {
                std::arch::asm!("rdtscp", out("eax") lo, out("edx") hi, out("ecx") processor, options(nostack, preserves_flags));
            }

            return ((u64::from(hi) << 32) | u64::from(lo), u64::from(processor));
        }
    }

    let _ = aux;

    (cycle_counter(), 0)
}

/// `xgetbv` of register `index`, as (`edx`, `eax`).
pub(super) fn xgetbv(index: u32) -> Res<(u64, u64)> {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::{asm, x86_64::__cpuid_count};

        let maximum = __cpuid_count(0, 0).eax;
        let features = if maximum >= 0xd {
            __cpuid_count(0xd, 1).eax
        } else {
            0
        };

        xgetbv_prerequisites(index, __cpuid_count(1, 0).ecx, features).map_err(Trap::new)?;
        let hi: u32;
        let lo: u32;

        // SAFETY: real CPUID above establishes XSAVE, OSXSAVE, and index-1 support when
        // required. Invalid indices never reach the instruction.
        unsafe {
            asm!("xgetbv", in("ecx") index, out("edx") hi, out("eax") lo,
                options(nomem, nostack, preserves_flags));
        }
        Ok((u64::from(hi), u64::from(lo)))
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = index;

        Err(Trap::new(NEEDS_X86))
    }
}

/// `rdrand` or `rdseed` of `size` bytes: the value and the carry flag. A processor without the
/// instruction draws from the system's randomness.
pub(super) fn random(seed: bool, size: u16) -> (u64, u64) {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::{asm, x86_64::__cpuid_count};

        let available = if seed {
            __cpuid_count(0, 0).eax >= 7 && __cpuid_count(7, 0).ebx & (1 << 18) != 0
        } else {
            __cpuid_count(1, 0).ecx & (1 << 30) != 0
        };

        if !available {
            return system_random(size);
        }

        let carry: u8;

        // SAFETY: real CPUID guards the fixed instruction. Each attempt preserves the
        // hardware destination and CF, including resource-exhaustion failure.
        let value = unsafe {
            macro_rules! attempt {
                ($instruction:literal, $modifier:literal, $ty:ty) => {{
                    let result: $ty;
                    asm!(concat!($instruction, " {result:", $modifier, "}"), "setc {carry}", result = out(reg) result, carry = out(reg_byte) carry, options(nomem, nostack));
                    result as u64
                }};
            }

            match (seed, size) {
                (false, 2) => attempt!("rdrand", "x", u16),
                (false, 4) => attempt!("rdrand", "e", u32),
                (false, _) => attempt!("rdrand", "r", u64),
                (true, 2) => attempt!("rdseed", "x", u16),
                (true, 4) => attempt!("rdseed", "e", u32),
                (true, _) => attempt!("rdseed", "r", u64),
            }
        };

        (value, u64::from(carry))
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = seed;

        system_random(size)
    }
}

/// A random value of `size` bytes from the system, with the carry flag of a draw that succeeded.
fn system_random(size: u16) -> (u64, u64) {
    use std::hash::BuildHasher;

    static DRAWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let draw = DRAWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // Each `RandomState` is keyed from the system's randomness.
    let value = std::collections::hash_map::RandomState::new().hash_one(draw);

    (value & (u64::MAX >> (64 - 8 * size)), 1)
}

/// `eax`, `ebx`, `ecx` and `edx` of the processor's `cpuid`.
pub(super) fn cpuid(leaf: u32, subleaf: u32) -> Res<[u64; 4]> {
    #[cfg(target_arch = "x86_64")]
    {
        // CPUID is mandatory on x86-64; the standard wrapper preserves ABI registers.
        let info = std::arch::x86_64::__cpuid_count(leaf, subleaf);

        Ok([info.eax, info.ebx, info.ecx, info.edx].map(u64::from))
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (leaf, subleaf);

        Err(Trap::new(
            "CPUID execution requires an x86-64 interpreter host",
        ))
    }
}

pub(super) fn cycle_counter() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        let hi: u32;
        let lo: u32;

        // SAFETY: every x86-64 processor has `rdtsc`. No process memory is read.
        unsafe {
            std::arch::asm!("rdtsc", out("eax") lo, out("edx") hi, options(nostack, preserves_flags));
        }
        (u64::from(hi) << 32) | u64::from(lo)
    }
    #[cfg(target_arch = "aarch64")]
    {
        let counter: u64;

        // SAFETY: same user-space architectural virtual counter as native LLVM lowering.
        unsafe {
            std::arch::asm!("mrs {counter}, cntvct_el0", counter=out(reg) counter, options(nomem, nostack, preserves_flags));
        }
        counter
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        // No counter to read: successive reads still go forward.
        static TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

        TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }
}


// Intel SDM Vol.2D XGETBV and Vol.3A 15.5. The pure decision is testable
// without executing an unsupported optional processor instruction.
#[cfg(any(target_arch = "x86_64", test))]
fn xgetbv_prerequisites(index: u32, leaf1_ecx: u32, leafd1_eax: u32) -> Result<(), &'static str> {
    if index > 1 {
        return Err("XGETBV index must be 0 or 1");
    }

    if leaf1_ecx & (1 << 26) == 0 {
        return Err("XGETBV requires XSAVE support on the executing processor (CPUID)");
    }

    if leaf1_ecx & (1 << 27) == 0 {
        return Err("XGETBV requires OSXSAVE enabled by the executing operating system (CPUID)");
    }

    if index == 1 && leafd1_eax & (1 << 2) == 0 {
        return Err("XGETBV index 1 is unavailable on the executing processor (CPUID)");
    }

    Ok(())
}

#[cfg(test)]
mod xgetbv_tests {
    use super::xgetbv_prerequisites;

    #[test]
    fn capabilities_guard_both_indices_without_executing_xgetbv() {
        let xsave = 1 << 26;
        let osxsave = 1 << 27;
        let xgetbv1 = 1 << 2;

        for index in [0, 1] {
            for features in [0, xgetbv1] {
                assert!(
                    xgetbv_prerequisites(index, 0, features)
                        .unwrap_err()
                        .contains("XSAVE")
                );
                assert!(
                    xgetbv_prerequisites(index, osxsave, features)
                        .unwrap_err()
                        .contains("XSAVE")
                );
                assert!(
                    xgetbv_prerequisites(index, xsave, features)
                        .unwrap_err()
                        .contains("OSXSAVE")
                );
            }
        }

        assert!(xgetbv_prerequisites(0, xsave | osxsave, 0).is_ok());
        assert!(xgetbv_prerequisites(0, xsave | osxsave, xgetbv1).is_ok());
        assert!(
            xgetbv_prerequisites(1, xsave | osxsave, 0)
                .unwrap_err()
                .contains("index 1")
        );
        assert!(xgetbv_prerequisites(1, xsave | osxsave, xgetbv1).is_ok());

        for index in [2, 3, u32::MAX] {
            assert!(
                xgetbv_prerequisites(index, xsave | osxsave, xgetbv1)
                    .unwrap_err()
                    .contains("index")
            );
        }
    }
}

#[cfg(test)]
mod system_random_tests {
    use super::system_random;

    #[test]
    fn a_draw_fits_its_register_and_differs_from_the_last() {
        for size in [2, 4] {
            let (value, carry) = system_random(size);

            assert!(value < 1 << (8 * size), "{value:#x} in {size} bytes");
            assert_eq!(carry, 1);
        }

        assert_ne!(system_random(8), system_random(8));
    }
}
