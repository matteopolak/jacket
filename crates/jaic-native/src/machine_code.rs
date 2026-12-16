//! Small machine-code helpers native backends define in the program as bytes: single
//! instructions (`rdtsc`, `cpuid`, `xgetbv`, `pause`) no code generator has an operation for, as
//! functions of the platform's C calling convention. The fiber switch is in `jaic::fiber::code`.
//!
//! `cpuid` (leaf, subleaf, out) and `xgetbv` (index, out) store their results at `out`: `cpuid`
//! eax, ebx, ecx and edx, `xgetbv` edx then eax, each 4 bytes. `rdtscp`, the fences, `prefetch`,
//! `rdrand`, `rdseed` and `syscall` have code that depends on their operands or the convention.

use jaic::ir::{ArmSha, X86Fence, X86Prefetch, X86Sha};

pub const AARCH64_CYCLES: [u8; 8] = [
    0x40, 0xe0, 0x3b, 0xd5, // mrs x0, cntvct_el0
    0xc0, 0x03, 0x5f, 0xd6, // ret
];

pub const AARCH64_YIELD: [u8; 8] = [
    0x3f, 0x20, 0x03, 0xd5, // yield
    0xc0, 0x03, 0x5f, 0xd6, // ret
];

pub const X64_CYCLES: [u8; 10] = [
    0x0f, 0x31, // rdtsc
    0x48, 0xc1, 0xe2, 0x20, // shl rdx, 32
    0x48, 0x09, 0xd0, // or rax, rdx
    0xc3, // ret
];

pub const X64_PAUSE: [u8; 3] = [0xf3, 0x90, 0xc3]; // pause; ret

pub const X64_CPUID: [u8; 27] = [
    0x53, // push rbx
    0x89, 0xf8, // mov eax, edi
    0x89, 0xf1, // mov ecx, esi
    0x49, 0x89, 0xd0, // mov r8, rdx
    0x0f, 0xa2, // cpuid
    0x41, 0x89, 0x00, // mov [r8], eax
    0x41, 0x89, 0x58, 0x04, // mov [r8 + 4], ebx
    0x41, 0x89, 0x48, 0x08, // mov [r8 + 8], ecx
    0x41, 0x89, 0x50, 0x0c, // mov [r8 + 12], edx
    0x5b, // pop rbx
    0xc3, // ret
];

pub const X64_XGETBV: [u8; 11] = [
    0x89, 0xf9, // mov ecx, edi
    0x0f, 0x01, 0xd0, // xgetbv
    0x89, 0x16, // mov [rsi], edx
    0x89, 0x46, 0x04, // mov [rsi + 4], eax
    0xc3, // ret
];

// The Microsoft x64 versions: arguments in rcx, rdx, r8.
pub const WIN64_CPUID: [u8; 24] = [
    0x53, // push rbx
    0x89, 0xc8, // mov eax, ecx
    0x89, 0xd1, // mov ecx, edx
    0x0f, 0xa2, // cpuid
    0x41, 0x89, 0x00, // mov [r8], eax
    0x41, 0x89, 0x58, 0x04, // mov [r8 + 4], ebx
    0x41, 0x89, 0x48, 0x08, // mov [r8 + 8], ecx
    0x41, 0x89, 0x50, 0x0c, // mov [r8 + 12], edx
    0x5b, // pop rbx
    0xc3, // ret
];

pub const WIN64_XGETBV: [u8; 14] = [
    0x49, 0x89, 0xd0, // mov r8, rdx
    0x0f, 0x01, 0xd0, // xgetbv
    0x41, 0x89, 0x10, // mov [r8], edx
    0x41, 0x89, 0x40, 0x04, // mov [r8 + 4], eax
    0xc3, // ret
];

// The x86-64 helpers whose code depends on their operands; `win64` is the Microsoft x64
// convention (first argument in `rcx`, `rdi` and `rsi` kept) rather than System V (first argument
// in `rdi`).

/// The `ModRM` `rm` field of the first argument register.
fn first_arg(win64: bool) -> u8 {
    if win64 {
        1
    } else {
        7
    }
}

/// A SHA extension instruction: `(dst, a, b)`, or `(dst, a, b, wk)` for `sha256rnds2`, the
/// addresses of 16-byte values. It loads `a` into `xmm1` and `b` into `xmm2` (`wk` into `xmm0`),
/// runs the instruction on them and stores `xmm1` at `dst`. The `xmm` registers it uses are
/// caller-saved in both conventions.
pub fn x64_sha(op: X86Sha, win64: bool) -> Vec<u8> {
    // The register of each address argument: the number and whether it is `r8` or above.
    let regs: [(u8, bool); 4] = if win64 {
        [(1, false), (2, false), (0, true), (1, true)]
    } else {
        [(7, false), (6, false), (2, false), (1, false)]
    };
    // `movdqu xmm<reg>, [address]` (load) or `movdqu [address], xmm<reg>` (store).
    let movdqu = |code: &mut Vec<u8>, load: bool, xmm: u8, (rm, high): (u8, bool)| {
        code.push(0xf3);

        if high {
            code.push(0x41); // REX.B
        }

        code.extend([
            0x0f,
            if load {
                0x6f
            } else {
                0x7f
            },
            xmm << 3 | rm,
        ]);
    };
    let mut code = Vec::new();

    movdqu(&mut code, true, 1, regs[1]);
    movdqu(&mut code, true, 2, regs[2]);

    if op == X86Sha::Sha256Rnds2 {
        movdqu(&mut code, true, 0, regs[3]);
    }

    let (opcode, immediate): ([u8; 3], Option<u8>) = match op {
        X86Sha::Sha1Rnds4(function) => ([0x0f, 0x3a, 0xcc], Some(function & 3)),
        X86Sha::Sha1Nexte => ([0x0f, 0x38, 0xc8], None),
        X86Sha::Sha1Msg1 => ([0x0f, 0x38, 0xc9], None),
        X86Sha::Sha1Msg2 => ([0x0f, 0x38, 0xca], None),
        X86Sha::Sha256Rnds2 => ([0x0f, 0x38, 0xcb], None),
        X86Sha::Sha256Msg1 => ([0x0f, 0x38, 0xcc], None),
        X86Sha::Sha256Msg2 => ([0x0f, 0x38, 0xcd], None),
    };

    code.extend(opcode);
    code.push(0xc0 | 1 << 3 | 2); // <op> xmm1, xmm2
    code.extend(immediate);
    movdqu(&mut code, false, 1, regs[0]);
    code.push(0xc3); // ret
    code
}

/// An Arm SHA instruction: `(dst, a, ..)`, the addresses of the result and of the operands, in the
/// order of `ArmSha`. It loads operand `i` into `v<i>` (a 32-bit scalar into `s<i>`), runs the
/// instruction on `v0`, `v1`, `v2` and stores `v0` at `dst`. The registers are caller-saved.
pub fn a64_sha(op: ArmSha) -> Vec<u8> {
    let (base, scalar_operand): (u32, Option<usize>) = match op {
        ArmSha::Sha1c => (0x5e00_0000, Some(1)),
        ArmSha::Sha1p => (0x5e00_1000, Some(1)),
        ArmSha::Sha1m => (0x5e00_2000, Some(1)),
        ArmSha::Sha1su0 => (0x5e00_3000, None),
        ArmSha::Sha256h => (0x5e00_4000, None),
        ArmSha::Sha256h2 => (0x5e00_5000, None),
        ArmSha::Sha256su1 => (0x5e00_6000, None),
        ArmSha::Sha1h => (0x5e28_0800, Some(0)),
        ArmSha::Sha1su1 => (0x5e28_1800, None),
        ArmSha::Sha256su0 => (0x5e28_2800, None),
        ArmSha::Sha512h => (0xce60_8000, None),
        ArmSha::Sha512h2 => (0xce60_8400, None),
        ArmSha::Sha512su1 => (0xce60_8800, None),
        ArmSha::Sha512su0 => (0xcec0_8000, None),
    };
    let mut words = Vec::new();

    for i in 0..op.sources() as u32 {
        // `ldr q<i>, [x<i + 1>]`, or `ldr s<i>, [x<i + 1>]` for a scalar.
        let load: u32 = if scalar_operand == Some(i as usize) {
            0xbd40_0000
        } else {
            0x3dc0_0000
        };

        words.push(load | (i + 1) << 5 | i);
    }

    // `Vd` is `v0` (`s0` for `sha1h`, which reads and writes the same register), `Vn` is `v1`
    // and `Vm` is `v2`.
    let operands = match op.sources() {
        1 => 0,
        2 => 1 << 5,
        _ => 1 << 5 | 2 << 16,
    };

    words.push(base | operands);
    // `str q0, [x0]`, or `str s0, [x0]` for `sha1h`.
    words.push(if op == ArmSha::Sha1h {
        0xbd00_0000
    } else {
        0x3d80_0000
    });
    words.push(0xd65f_03c0); // ret
    // Instructions are little-endian words (the arm64 targets are all little-endian).
    words
        .iter()
        .flat_map(|w| {
            [
                *w as u8,
                (*w >> 8) as u8,
                (*w >> 16) as u8,
                (*w >> 24) as u8,
            ]
        })
        .collect()
}

/// `rdtscp(out) -> timestamp`, storing `IA32_TSC_AUX` as 4 bytes at `out`.
pub fn x64_rdtscp(win64: bool) -> Vec<u8> {
    vec![
        0x49,
        0x89,
        0xc0 | first_arg(win64) << 3, // mov r8, <arg>
        0x0f,
        0x01,
        0xf9, // rdtscp
        0x41,
        0x89,
        0x08, // mov [r8], ecx
        0x48,
        0xc1,
        0xe2,
        0x20, // shl rdx, 32
        0x48,
        0x09,
        0xd0, // or rax, rdx
        0xc3, // ret
    ]
}

/// `lfence`, `sfence` or `mfence`.
pub fn x64_fence(kind: X86Fence) -> Vec<u8> {
    let modrm = match kind {
        X86Fence::Load => 0xe8,
        X86Fence::Store => 0xf8,
        X86Fence::Full => 0xf0,
    };

    vec![0x0f, 0xae, modrm, 0xc3] // <fence>; ret
}

/// `prefetch<hint> [address]`.
pub fn x64_prefetch(hint: X86Prefetch, win64: bool) -> Vec<u8> {
    let reg = match hint {
        X86Prefetch::NonTemporal => 0,
        X86Prefetch::T0 => 1,
        X86Prefetch::T1 => 2,
        X86Prefetch::T2 => 3,
    };

    vec![0x0f, 0x18, first_arg(win64) | reg << 3, 0xc3] // prefetch<hint> [<arg>]; ret
}

/// `rdrand` or `rdseed` of `bits` (16, 32 or 64): `(out) -> value`, storing the success flag
/// (CF) as a byte at `out`.
pub fn x64_random(seed: bool, bits: u8, win64: bool) -> Vec<u8> {
    let mut code = match bits {
        16 => vec![0x66],
        64 => vec![0x48],
        _ => vec![],
    };

    code.extend([
        0x0f,
        0xc7,
        if seed {
            0xf8
        } else {
            0xf0
        }, // rdrand/rdseed eax
        0x0f,
        0x92,
        0xc2, // setc dl
        0x88,
        0x10 | first_arg(win64), // mov [<arg>], dl
        0xc3,                    // ret
    ]);
    code
}

/// `syscall(args) -> result`: the seven words at `args` are the number and the arguments of the
/// kernel's convention (rax; rdi, rsi, rdx, r10, r8, r9). The kernel keeps every register but rax,
/// rcx and r11; Microsoft x64 also wants rdi and rsi back.
pub fn x64_syscall(win64: bool) -> Vec<u8> {
    let mut code = Vec::new();

    if win64 {
        code.extend([0x57, 0x56]); // push rdi; push rsi
    }

    code.extend([
        0x49,
        0x89,
        0xc3 | first_arg(win64) << 3, // mov r11, <arg>
        0x49,
        0x8b,
        0x7b,
        0x08, // mov rdi, [r11 + 8]
        0x49,
        0x8b,
        0x73,
        0x10, // mov rsi, [r11 + 16]
        0x49,
        0x8b,
        0x53,
        0x18, // mov rdx, [r11 + 24]
        0x4d,
        0x8b,
        0x53,
        0x20, // mov r10, [r11 + 32]
        0x4d,
        0x8b,
        0x43,
        0x28, // mov r8, [r11 + 40]
        0x4d,
        0x8b,
        0x4b,
        0x30, // mov r9, [r11 + 48]
        0x49,
        0x8b,
        0x03, // mov rax, [r11]
        0x0f,
        0x05, // syscall
    ]);

    if win64 {
        code.extend([0x5e, 0x5f]); // pop rsi; pop rdi
    }

    code.push(0xc3); // ret
    code
}

#[cfg(test)]
mod sha_tests {
    use super::*;

    #[test]
    fn arm_sha_loads_its_operands_from_the_argument_registers() {
        // Checked against `llvm-mc --disassemble -triple=aarch64 -mattr=+sha2,+sha3`.
        let words = |op| {
            a64_sha(op)
                .chunks(4)
                .map(|w| {
                    u32::from(w[0])
                        | u32::from(w[1]) << 8
                        | u32::from(w[2]) << 16
                        | u32::from(w[3]) << 24
                })
                .collect::<Vec<_>>()
        };

        assert_eq!(
            words(ArmSha::Sha256h),
            [
                0x3dc0_0020, // ldr q0, [x1]
                0x3dc0_0041, // ldr q1, [x2]
                0x3dc0_0062, // ldr q2, [x3]
                0x5e02_4020, // sha256h q0, q1, v2.4s
                0x3d80_0000, // str q0, [x0]
                0xd65f_03c0,
            ]
        );
        assert_eq!(words(ArmSha::Sha1c)[1], 0xbd40_0041); // ldr s1, [x2]
        assert_eq!(
            words(ArmSha::Sha1h),
            [0xbd40_0020, 0x5e28_0800, 0xbd00_0000, 0xd65f_03c0]
        );
    }

    #[test]
    fn sha256rnds2_loads_its_operands_from_the_argument_registers() {
        // Checked against `llvm-mc --disassemble -mattr=+sha`.
        assert_eq!(
            x64_sha(X86Sha::Sha256Rnds2, false),
            [
                0xf3, 0x0f, 0x6f, 0x0e, // movdqu xmm1, [rsi]
                0xf3, 0x0f, 0x6f, 0x12, // movdqu xmm2, [rdx]
                0xf3, 0x0f, 0x6f, 0x01, // movdqu xmm0, [rcx]
                0x0f, 0x38, 0xcb, 0xca, // sha256rnds2 xmm1, xmm2, xmm0
                0xf3, 0x0f, 0x7f, 0x0f, // movdqu [rdi], xmm1
                0xc3,
            ]
        );
        assert_eq!(
            x64_sha(X86Sha::Sha256Rnds2, true),
            [
                0xf3, 0x0f, 0x6f, 0x0a, // movdqu xmm1, [rdx]
                0xf3, 0x41, 0x0f, 0x6f, 0x10, // movdqu xmm2, [r8]
                0xf3, 0x41, 0x0f, 0x6f, 0x01, // movdqu xmm0, [r9]
                0x0f, 0x38, 0xcb, 0xca, // sha256rnds2 xmm1, xmm2, xmm0
                0xf3, 0x0f, 0x7f, 0x09, // movdqu [rcx], xmm1
                0xc3,
            ]
        );
    }

    #[test]
    fn sha1rnds4_appends_its_function_number() {
        let code = x64_sha(X86Sha::Sha1Rnds4(6), false);

        assert_eq!(&code[8..13], [0x0f, 0x3a, 0xcc, 0xca, 0x02]);
    }
}
