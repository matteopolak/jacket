//! Small machine-code helpers native backends define in the program as bytes: single
//! instructions (`rdtsc`, `cpuid`, `xgetbv`, `pause`) no code generator has an operation for, as
//! functions of the platform's C calling convention. The fiber switch is in `jaic::fiber::code`.
//!
//! `cpuid` (leaf, subleaf, out) and `xgetbv` (index, out) store their results at `out`: `cpuid`
//! eax, ebx, ecx and edx, `xgetbv` edx then eax, each 4 bytes. `rdtscp`, the fences, `prefetch`,
//! `rdrand`, `rdseed` and `syscall` have code that depends on their operands or the convention.

use jaic::ir::{X86Fence, X86Prefetch};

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
