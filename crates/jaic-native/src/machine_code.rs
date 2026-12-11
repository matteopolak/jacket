//! Small machine-code helpers native backends define in the program as bytes: single
//! instructions (`rdtsc`, `cpuid`, `xgetbv`, `pause`) no code generator has an operation for, as
//! functions of the platform's C calling convention. The fiber switch is in `jaic::fiber::code`.
//!
//! `cpuid` (leaf, subleaf, out) and `xgetbv` (index, out) store their results at `out`: `cpuid`
//! eax, ebx, ecx and edx, `xgetbv` edx then eax, each 4 bytes.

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
