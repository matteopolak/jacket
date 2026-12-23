//! Every encoding of the `jaic-isa` table run twice from one random register file: by the
//! processor, from the bytes `encode` wrote, and by `jaic_isa::x64::run`. All registers,
//! flags and memory must agree. Encodings this processor lacks the feature of are listed and
//! left out. Run with `cargo test -p jaic-asm --test x64_isa_hardware -- --include-ignored`.
#![cfg(all(target_arch = "x86_64", target_os = "linux"))]
#![allow(
    unsafe_code,
    reason = "the test writes machine code to a page and calls it"
)]
#![allow(
    clippy::disallowed_methods,
    reason = "the bytes are x86's own, on an x86 host"
)]

use std::collections::{BTreeMap, BTreeSet};

use jaic_asm::x64::table::{Address, Insn, Operand, encode, mmx};
use jaic_isa::x64::{
    Arg, Class, Conv, Enc, Fault, Flags, Instruction, Layout, Memory, Op, Sem, Space, State, StrOp,
    VOp, W, XOp, flags, instructions, lengths, operands, run, sizes,
};

/// xorshift64*.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }

    fn byte(&mut self, n: u8) -> u8 {
        u8::try_from(self.below(u64::from(n))).unwrap()
    }

    /// Bytes that are often interesting: special floats, small and edge integers.
    fn fill(&mut self, out: &mut [u8]) {
        for chunk in out.chunks_mut(8) {
            let value = match self.below(12) {
                0 => 0,
                1 => u64::MAX,
                2 => 0x7ff0_0000_0000_0000 | self.below(2) << 63,
                3 => 0x7ff8_0000_0000_0001 | self.below(2) << 63,
                4 => 0x7f80_0001_7fc0_0002,
                5 => 0x3f80_0000_bf00_0000,
                6 => 0x0000_0001_8000_0000,
                7 => self.below(256) * 0x0101_0101_0101_0101,
                8 => 0x8000_7fff_0080_ff7f,
                // Ordinary floats, so arithmetic has something to round.
                9 => {
                    u64::from(((self.below(2000) as f32 - 1000.0) / 7.0).to_bits()) * 0x1_0000_0001
                }
                10 => ((self.below(2_000_000) as f64 - 1_000_000.0) / 13.0).to_bits(),
                _ => self.next(),
            };

            chunk.copy_from_slice(&value.to_le_bytes()[..chunk.len()]);
        }
    }
}

const BUFFER: usize = 4096;

/// The registers as the generated code loads and stores them.
#[repr(C, align(64))]
#[derive(Clone)]
struct Cpu {
    vector: [[u8; 64]; 32],
    gpr: [u64; 16],
    mask: [u64; 8],
    mmx: [[u8; 8]; 8],
    flags: u64,
}

#[repr(C, align(64))]
struct Scratch([u8; BUFFER]);

/// Which register files the processor has.
#[derive(Clone, Copy)]
struct Host {
    avx: bool,
    avx512: bool,
}

/// An executable page.
struct Page {
    at: *mut u8,
    bytes: usize,
}

impl Page {
    fn new() -> Page {
        use rustix::mm::{MapFlags, ProtFlags, mmap_anonymous};

        let bytes = 1 << 16;
        // SAFETY: a fresh anonymous mapping.
        let at = unsafe {
            mmap_anonymous(
                std::ptr::null_mut(),
                bytes,
                ProtFlags::READ | ProtFlags::WRITE | ProtFlags::EXEC,
                MapFlags::PRIVATE,
            )
        }
        .expect("map an executable page");

        Page {
            at: at.cast(),
            bytes,
        }
    }

    fn call(&mut self, code: &[u8]) {
        assert!(code.len() <= self.bytes);
        // SAFETY: the page is ours and large enough; the code is a complete `sysv64` function
        // that saves what it must.
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), self.at, code.len());
            let f: extern "sysv64" fn() = std::mem::transmute(self.at);

            f();
        }
    }
}

/// `movabs rax, address`.
fn address_in_rax(out: &mut Vec<u8>, address: u64) {
    out.extend([0x48, 0xb8]);
    out.extend(address.to_le_bytes());
}

/// `op reg, [rax + at]` with a `REX` or plain prefix already pushed.
fn at_rax(out: &mut Vec<u8>, reg: u8, at: usize) {
    out.push(0x80 | (reg & 7) << 3);
    out.extend(u32::try_from(at).unwrap().to_le_bytes());
}

/// Moves one vector register from (`store` false) or to `[rax + at]`.
fn vector_move(out: &mut Vec<u8>, host: Host, register: u8, at: usize, store: bool) {
    let op = if store {
        0x7f
    } else {
        0x6f
    };
    let high = register >> 3 & 1;

    if host.avx512 {
        // `vmovdqu64`.
        let top = register >> 4 & 1;

        out.extend([
            0x62,
            (high ^ 1) << 7 | 0x60 | (top ^ 1) << 4 | 1,
            0xfe,
            0x48,
        ]);
    } else if host.avx {
        out.extend([0xc4, (high ^ 1) << 7 | 0x61, 0x7e]);
    } else {
        out.push(0xf3);

        if high == 1 {
            out.push(0x44);
        }

        out.push(0x0f);
    }

    out.push(op);
    at_rax(out, register, at);
}

/// `kmovq`, between `k` and `[rax + at]`.
fn mask_move(out: &mut Vec<u8>, register: u8, at: usize, store: bool) {
    out.extend([
        0xc4,
        0xe1,
        0xf8,
        if store {
            0x91
        } else {
            0x90
        },
    ]);
    at_rax(out, register, at);
}

/// A function that loads `cpu`, runs `instruction` and stores the registers back.
fn harness(host: Host, cpu: *const Cpu, instruction: &[u8]) -> Vec<u8> {
    use std::mem::offset_of;

    let base = cpu as u64;
    let vectors = if host.avx512 {
        32
    } else {
        16
    };
    let mut out = vec![
        0x53, 0x55, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57, // push callee-saved
    ];

    address_in_rax(&mut out, base);

    for r in 0..vectors {
        let at = offset_of!(Cpu, vector) + usize::from(r) * 64;

        vector_move(&mut out, host, r, at, false);
    }

    if host.avx512 {
        for k in 0..8 {
            let at = offset_of!(Cpu, mask) + usize::from(k) * 8;

            mask_move(&mut out, k, at, false);
        }
    }

    for m in 0..8 {
        out.extend([0x0f, 0x6f]);
        at_rax(&mut out, m, offset_of!(Cpu, mmx) + usize::from(m) * 8);
    }

    // push qword [rax + flags]; popfq
    out.push(0xff);
    at_rax(&mut out, 6, offset_of!(Cpu, flags));
    out.push(0x9d);

    // Every register but `rsp`, `rax` last: it holds the pointer.
    for r in (1..16u8).filter(|&r| r != 4) {
        out.extend([0x48 | (r >> 3) << 2, 0x8b]);
        at_rax(&mut out, r, offset_of!(Cpu, gpr) + usize::from(r) * 8);
    }

    out.extend([0x48, 0x8b]);
    at_rax(&mut out, 0, offset_of!(Cpu, gpr));

    out.extend_from_slice(instruction);

    // movabs [gpr0], rax
    out.extend([0x48, 0xa3]);
    out.extend((base + offset_of!(Cpu, gpr) as u64).to_le_bytes());
    address_in_rax(&mut out, base);

    for r in (1..16u8).filter(|&r| r != 4) {
        out.extend([0x48 | (r >> 3) << 2, 0x89]);
        at_rax(&mut out, r, offset_of!(Cpu, gpr) + usize::from(r) * 8);
    }

    // pushfq; pop qword [rax + flags]; cld
    out.extend([0x9c, 0x8f]);
    at_rax(&mut out, 0, offset_of!(Cpu, flags));
    out.push(0xfc);

    for r in 0..vectors {
        let at = offset_of!(Cpu, vector) + usize::from(r) * 64;

        vector_move(&mut out, host, r, at, true);
    }

    if host.avx512 {
        for k in 0..8 {
            let at = offset_of!(Cpu, mask) + usize::from(k) * 8;

            mask_move(&mut out, k, at, true);
        }
    }

    for m in 0..8 {
        out.extend([0x0f, 0x7f]);
        at_rax(&mut out, m, offset_of!(Cpu, mmx) + usize::from(m) * 8);
    }

    // emms
    out.extend([0x0f, 0x77]);

    if host.avx {
        // vzeroupper
        out.extend([0xc5, 0xf8, 0x77]);
    }

    out.extend([
        0x41, 0x5f, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5d, 0x5b, 0xc3,
    ]);
    out
}

/// The scratch buffer as the evaluator sees it, at the address the processor uses.
struct Window {
    base: u64,
    bytes: [u8; BUFFER],
}

impl Window {
    fn range(&self, address: u64, length: usize) -> Result<std::ops::Range<usize>, Fault> {
        let at = address.wrapping_sub(self.base);

        usize::try_from(at)
            .ok()
            .filter(|&at| at + length <= BUFFER)
            .map(|at| at..at + length)
            .ok_or(Fault::Memory(address))
    }
}

impl Memory for Window {
    fn load(&mut self, address: u64, bytes: &mut [u8]) -> Result<(), Fault> {
        let range = self.range(address, bytes.len())?;

        bytes.copy_from_slice(&self.bytes[range]);
        Ok(())
    }

    fn store(&mut self, address: u64, bytes: &[u8]) -> Result<(), Fault> {
        let range = self.range(address, bytes.len())?;

        self.bytes[range].copy_from_slice(bytes);
        Ok(())
    }

    fn update(
        &mut self,
        address: u64,
        length: usize,
        change: &mut dyn FnMut(&mut [u8]),
    ) -> Result<(), Fault> {
        let range = self.range(address, length)?;

        change(&mut self.bytes[range]);
        Ok(())
    }
}

/// Whether the processor has what an encoding at this length needs.
fn supported(sem: Sem, enc: &Enc, length: u16) -> bool {
    macro_rules! has {
        ($name:tt) => {
            std::arch::is_x86_feature_detected!($name)
        };
    }

    // 128 and 256-bit AVX-512 need the vector-length extension.
    if enc.space == Space::Evex && matches!(sem, Sem::Vector(_)) && length < 64 && !has!("avx512vl")
    {
        return false;
    }

    let wide = match length {
        64 => has!("avx512f"),
        32 => has!("avx"),
        _ => true,
    };

    wide && match enc.feature {
        "x86-64" | "CMOV" | "CX8" | "TSC" | "MMX" | "SSE" | "SSE2" => true,
        "SSE3" => has!("sse3"),
        "SSSE3" => has!("ssse3"),
        "SSE4_1" => has!("sse4.1"),
        "SSE4_2" => has!("sse4.2"),
        "POPCNT" => has!("popcnt"),
        "LZCNT" => has!("lzcnt"),
        "BMI1" => has!("bmi1"),
        "BMI2" => has!("bmi2"),
        "ADX" => has!("adx"),
        "MOVBE" => has!("movbe"),
        "CMPXCHG16B" => has!("cmpxchg16b"),
        "LAHF_SAHF" => true,
        "AVX" => has!("avx"),
        "AVX2" => has!("avx2"),
        "FMA" => has!("fma"),
        "F16C" => has!("f16c"),
        "AES" => has!("aes"),
        "PCLMULQDQ" => has!("pclmulqdq"),
        "VAES" => has!("vaes"),
        "VPCLMULQDQ" => has!("vpclmulqdq"),
        "SHA" => has!("sha"),
        "GFNI" => has!("gfni"),
        "AVX512F" => has!("avx512f"),
        "AVX512BW" => has!("avx512bw"),
        "AVX512DQ" => has!("avx512dq"),
        "AVX512CD" => has!("avx512cd"),
        "AVX512_IFMA" => has!("avx512ifma"),
        "AVX512VBMI" => has!("avx512vbmi"),
        "AVX512_VBMI2" => has!("avx512vbmi2"),
        "AVX512_BITALG" => has!("avx512bitalg"),
        "AVX512_VPOPCNTDQ" => has!("avx512vpopcntdq"),
        "AVX512_VNNI" => has!("avx512vnni"),
        // Cache-line and prefetch hints, and what `std` cannot ask about.
        _ => false,
    }
}

/// Instructions whose results the machine decides, or that leave the harness.
fn skipped(sem: Sem) -> bool {
    match sem {
        Sem::Core(op) => matches!(
            op,
            Op::Int3 | Op::Rdtsc | Op::Rdtscp | Op::Rdrand | Op::Rdseed | Op::Cpuid | Op::Syscall
        ),
        // `ldmxcsr` of random bits would unmask exceptions in the test itself.
        Sem::Scalar(op) => matches!(
            op,
            XOp::Int | XOp::Xgetbv | XOp::Rdpid | XOp::Ldmxcsr | XOp::Stmxcsr
        ),
        _ => false,
    }
}

struct Case {
    cpu: Box<Cpu>,
    window: Box<Window>,
    operands: Vec<Operand>,
    mask: Option<(u8, bool)>,
}

#[expect(clippy::too_many_arguments, reason = "one random case's choices")]
fn case(
    rng: &mut Rng,
    host: Host,
    scratch: u64,
    sem: Sem,
    enc: &Enc,
    size: u16,
    length: u16,
    memory: bool,
) -> Case {
    let mut cpu = Box::new(Cpu {
        vector: [[0; 64]; 32],
        gpr: [0; 16],
        mask: [0; 8],
        mmx: [[0; 8]; 8],
        flags: 0x202 | rng.next() & Flags::STATUS,
    });
    let mut window = Box::new(Window {
        base: scratch,
        bytes: [0; BUFFER],
    });

    rng.fill(&mut window.bytes);

    for v in &mut cpu.vector[..if host.avx512 {
        32
    } else {
        16
    }] {
        rng.fill(v);

        if !host.avx {
            v[16..].fill(0);
        } else if !host.avx512 {
            v[32..].fill(0);
        }
    }

    for r in &mut cpu.gpr {
        let mut bytes = [0; 8];

        rng.fill(&mut bytes);
        *r = u64::from_le_bytes(bytes);
    }

    if host.avx512 {
        for k in &mut cpu.mask {
            *k = rng.next();
        }
    }

    for m in &mut cpu.mmx {
        rng.fill(m);
    }

    let registers = if enc.space == Space::Evex && rng.below(3) == 0 {
        32
    } else if length == 8 {
        8
    } else {
        16
    };
    let gpr = |rng: &mut Rng| loop {
        let r = rng.byte(16);

        if r != 4 {
            break r;
        }
    };
    let shape = operands(sem, enc);
    let mut used_base = None;
    let mut used_index = None;
    let mut address = |rng: &mut Rng, cpu: &mut Cpu| {
        let base = gpr(rng);
        let index = (rng.below(2) == 0).then(|| {
            loop {
                let r = gpr(rng);

                if r != base {
                    break (r, 1u8 << rng.byte(4));
                }
            }
        });
        let disp = [0, 64, -64, 128, -128][usize::from(rng.byte(5))];

        cpu.gpr[usize::from(base)] = scratch + 1024;
        used_base = Some(base);

        if let Some((r, _)) = index {
            cpu.gpr[usize::from(r)] = rng.below(5) * 64;
            used_index = Some(r);
        }

        Address {
            base: Some(base),
            index,
            disp,
        }
    };
    let mut ops: Vec<Operand> = shape
        .iter()
        .map(|&arg| match arg {
            Arg::Reg(Class::Gpr, _) => Operand::Gpr(gpr(rng)),
            Arg::RegMem(Class::Gpr, ..) if !memory => Operand::Gpr(gpr(rng)),
            Arg::Reg(Class::Vec, _) => Operand::Vec(rng.byte(registers)),
            Arg::RegMem(Class::Vec, ..) if !memory => Operand::Vec(rng.byte(registers)),
            Arg::Reg(Class::Mask, _) => Operand::Mask(rng.byte(8)),
            Arg::RegMem(Class::Mask, ..) if !memory => Operand::Mask(rng.byte(8)),
            Arg::RegMem(..) | Arg::Mem(_) => Operand::Mem(address(rng, &mut cpu)),
            Arg::Cl => Operand::Gpr(1),
            Arg::One => Operand::Imm(1),
            Arg::Vsib(..) => {
                let mut a = address(rng, &mut cpu);

                a.index = Some((rng.byte(registers), 1 << rng.byte(4)));
                Operand::Mem(a)
            }
            Arg::Imm(bytes) => {
                let bytes = if bytes == 0 {
                    size.min(4)
                } else {
                    u16::from(bytes)
                };
                let value = match bytes {
                    1 => i64::try_from(rng.below(128)).unwrap(),
                    2 => i64::try_from(rng.below(30_000)).unwrap(),
                    8 => rng.next().cast_signed(),
                    _ => i64::try_from(rng.below(1 << 31)).unwrap() - (1 << 30),
                };

                Operand::Imm(value)
            }
        })
        .collect();

    // A count in `cl` stays small enough to mean something; an address that uses `rcx` keeps
    // it.
    let cl_free = shape.contains(&Arg::Cl) && used_base != Some(1) && used_index != Some(1);

    if cl_free {
        cpu.gpr[1] = rng.below(70);
    }

    // A 16-bit double shift by more than 16 is undefined.
    if matches!(sem, Sem::Scalar(XOp::DoubleShift(_))) && size == 2 {
        if let Some(Operand::Imm(v)) = ops.last_mut() {
            *v %= 17;
        }

        if cl_free {
            cpu.gpr[1] %= 17;
        }
    }

    match sem {
        // Mostly a high half that keeps the quotient in range.
        Sem::Scalar(XOp::Div(signed))
            if rng.below(4) != 0
                && !matches!(used_base, Some(0 | 2))
                && !matches!(used_index, Some(0 | 2)) =>
        {
            cpu.gpr[2] = if signed && cpu.gpr[0] >> (size * 8 - 1) & 1 != 0 {
                u64::MAX
            } else {
                0
            };

            if size == 1 {
                cpu.gpr[0] &= 0x7f;
            }
        }
        Sem::Scalar(XOp::Str(op, _)) => {
            cpu.gpr[1] = rng.below(9);
            cpu.gpr[6] = scratch + 1024;
            cpu.gpr[7] = scratch + 2048;
            cpu.flags |= rng.below(2) * Flags::DF;

            // Compares that stop part way need some equal elements.
            if matches!(op, StrOp::Cmps) && rng.below(2) == 0 {
                let equal = window.bytes[1024..1024 + 24].to_vec();

                window.bytes[2048..2048 + 24].copy_from_slice(&equal);
            }
        }
        Sem::Scalar(XOp::Xlat) => cpu.gpr[3] = scratch + 1024,
        // A register bit offset reaches past the operand.
        Sem::Core(Op::Bt(_)) if memory => {
            if let Operand::Gpr(mut r) = ops[1] {
                while r == 4 || used_base == Some(r) || used_index == Some(r) {
                    r = (r + 1) % 16;
                }

                ops[1] = Operand::Gpr(r);
                cpu.gpr[usize::from(r)] = rng.below(512);
            }
        }
        _ => {}
    }

    if enc.layout == Layout::Vsib {
        let Some(Operand::Mem(a)) = ops.iter().find(|o| matches!(o, Operand::Mem(_))) else {
            unreachable!()
        };
        let index = a.index.unwrap().0;
        let index_bytes = match sem {
            Sem::Vector(VOp::Gather(i, _) | VOp::Scatter(i, _)) => usize::try_from(i).unwrap(),
            _ => 4,
        };

        for (i, chunk) in cpu.vector[usize::from(index)]
            .chunks_mut(index_bytes)
            .enumerate()
        {
            let value = (i as u64 * 3 + rng.below(3)).to_le_bytes();

            chunk.copy_from_slice(&value[..index_bytes]);
        }

        if !host.avx512 {
            cpu.vector[usize::from(index)][32..].fill(0);
        }

        // The other registers of a gather must differ from the index and each other.
        let mut next = 0;

        for o in &mut ops {
            if let Operand::Vec(n) = o {
                while next == index {
                    next += 1;
                }

                *n = next;
                next += 1;
            }
        }
    }

    let mask = (enc.space == Space::Evex).then(|| {
        // Which instructions take a write mask; non-temporal moves do not.
        let lane_wise =
            matches!(sem, Sem::Vector(op) if maskable(op)) && !matches!(enc.op, 0xe7 | 0x2b | 0x2a);

        if enc.layout == Layout::Vsib {
            Some((1 + rng.byte(7), false))
        } else if lane_wise && rng.below(3) == 0 {
            // A store to memory or a mask result can only merge.
            let zero = rng.below(2) == 0 && matches!(ops[0], Operand::Vec(_));
            Some((1 + rng.byte(7), zero))
        } else {
            None
        }
    });

    Case {
        cpu,
        window,
        operands: ops,
        mask: mask.flatten(),
    }
}

fn maskable(op: VOp) -> bool {
    !matches!(
        op,
        VOp::Nop
            | VOp::MovScalarInt(_)
            | VOp::Psadbw
            | VOp::Mpsadbw
            | VOp::ByteShift(_)
            | VOp::Pinsr(_)
            | VOp::Pextr(_)
            | VOp::Insertps
            | VOp::Extractps
            | VOp::MovHalf(_)
            | VOp::Movhlps
            | VOp::Movlhps
            | VOp::VecToMask(_)
            | VOp::MaskToVec(_)
            | VOp::BroadcastMask(_)
            | VOp::Pclmul(_)
            | VOp::Aes(_)
            | VOp::Comis(_)
            | VOp::Movmsk(_)
            | VOp::Cvt(Conv::ScalarToGpr(..) | Conv::GprToScalar(..))
    )
}

/// The flags this run need not agree on.
fn unspecified(sem: Sem, enc: &Enc, operands: &[Operand], cpu: &Cpu) -> u64 {
    let mut free = flags(sem).undefined;
    let shifts = matches!(
        sem,
        Sem::Core(Op::Shift(_)) | Sem::Scalar(XOp::DoubleShift(_) | XOp::RotateCarry(_))
    );

    // `OF` is defined for a count of one only.
    if shifts {
        let count = match (enc.op, operands.last()) {
            (0xd1, _) => 1,
            (_, Some(Operand::Imm(v))) => v.cast_unsigned(),
            _ => cpu.gpr[1],
        };

        if count & 63 != 1 {
            free |= Flags::OF;
        }
    }

    free
}

#[test]
#[ignore = "runs every encoding on this processor; run with --include-ignored"]
fn the_processor_and_the_evaluator_agree() {
    let host = Host {
        avx: std::arch::is_x86_feature_detected!("avx"),
        avx512: std::arch::is_x86_feature_detected!("avx512f")
            && std::arch::is_x86_feature_detected!("avx512bw"),
    };
    let mut page = Page::new();
    let mut scratch = Box::new(Scratch([0; BUFFER]));
    let mut shared = Box::new(Cpu {
        vector: [[0; 64]; 32],
        gpr: [0; 16],
        mask: [0; 8],
        mmx: [[0; 8]; 8],
        flags: 0,
    });
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut missing = BTreeSet::new();
    let mut wrong = BTreeMap::new();
    // How many cases of each instruction ran: all of one faulting would test nothing.
    let mut ran = BTreeMap::<&str, u32>::new();

    for instruction in instructions() {
        let sem = instruction.sem();

        if skipped(sem) {
            continue;
        }

        for enc in instruction.encodings() {
            if enc.layout == Layout::Missing {
                continue;
            }

            let shape = operands(sem, enc);
            let memory_forms: &[bool] = if shape.iter().any(|a| matches!(a, Arg::RegMem(..))) {
                &[false, true]
            } else {
                &[false]
            };
            let mut all = lengths(sem, enc).to_vec();

            if mmx(sem, enc) {
                all.push(8);
            }

            for &length in &all {
                if !supported(sem, enc, length) {
                    missing.insert(enc.feature);
                    continue;
                }

                for &size in sizes(sem, enc) {
                    if size == 1 && !enc.byte && sizes(sem, enc) != [1] {
                        continue;
                    }

                    for &memory in memory_forms {
                        // `lock` with a register destination is an invalid instruction.
                        if instruction.name.starts_with("lock_")
                            && !(matches!(shape[0], Arg::Mem(_))
                                || memory && matches!(shape[0], Arg::RegMem(..)))
                        {
                            continue;
                        }

                        for _ in 0..24 {
                            let ran = ran.entry(&instruction.name).or_default();

                            *ran += u32::from(check(
                                &mut rng,
                                &mut page,
                                host,
                                &mut scratch,
                                &mut shared,
                                instruction,
                                enc,
                                (size, length, memory),
                                &mut wrong,
                            ));
                        }
                    }
                }
            }
        }
    }

    let never: Vec<_> = ran
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(name, _)| name)
        .collect();

    println!(
        "{} cases ran; not on this processor: {missing:?}",
        ran.values().sum::<u32>()
    );
    assert!(
        wrong.is_empty(),
        "{} instructions disagree:\n{}",
        wrong.len(),
        wrong
            .values()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(never.is_empty(), "no case ran for {never:?}");
}

#[expect(clippy::too_many_arguments, reason = "the loop's state")]
fn check(
    rng: &mut Rng,
    page: &mut Page,
    host: Host,
    scratch: &mut Scratch,
    shared: &mut Cpu,
    instruction: &'static Instruction,
    enc: &'static Enc,
    (size, length, memory): (u16, u16, bool),
    wrong: &mut BTreeMap<String, String>,
) -> bool {
    let sem = instruction.sem();
    let base = scratch.0.as_mut_ptr() as u64;
    let mut c = case(rng, host, base, sem, enc, size, length, memory);
    let insn = Insn {
        instruction,
        enc,
        operands: &c.operands,
        size,
        length,
        mask: c.mask,
        broadcast: false,
    };
    let before = c.cpu.clone();
    let initial = c.window.bytes;
    let mut state = State::new(&mut *c.window);

    state.gpr = before.gpr;
    state.vector = before.vector;
    state.mmx = before.mmx;
    state.mask = before.mask;
    state.flags = Flags(before.flags & (Flags::STATUS | Flags::DF));

    let outcome = run(&insn, &mut state);
    let (gpr, vector, mmx_after, mask, flags_after) = (
        state.gpr,
        state.vector,
        state.mmx,
        state.mask,
        state.flags.0,
    );

    match outcome {
        Ok(()) => {}
        // These would fault on the processor too.
        Err(Fault::Divide) => return false,
        Err(fault) => {
            wrong
                .entry(instruction.name.clone())
                .or_insert_with(|| format!("{}: {fault:?} {:?}", instruction.name, c.operands));
            return false;
        }
    }

    *shared = (*before).clone();
    scratch.0 = initial;

    page.call(&harness(host, shared, &encode(&insn)));

    let mut differences = Vec::new();

    for r in (0..16).filter(|&r| r != 4) {
        if shared.gpr[r] != gpr[r] {
            differences.push(format!(
                "r{r} {:#x} want {:#x} was {:#x}",
                gpr[r], shared.gpr[r], before.gpr[r]
            ));
        }
    }

    // `rcp` and `rsqrt` approximate.
    let approximate = instruction.name.contains("rcp") || instruction.name.contains("rsqrt");
    // The order `dpps` adds in, and so which `NaN` survives, is the processor's own.
    let dot = instruction.name.contains("dpp");

    for r in 0..if host.avx512 {
        32
    } else {
        16
    } {
        let width = if host.avx512 {
            64
        } else if host.avx {
            32
        } else {
            16
        };
        let (mine, theirs) = (&vector[r][..width], &shared.vector[r][..width]);

        let double = instruction.name.ends_with('d');
        let slack =
            approximate && close(mine, theirs, double) || dot && same_nans(mine, theirs, double);

        if mine != theirs && !slack {
            differences.push(format!(
                "v{r} {mine:02x?} want {theirs:02x?} was {:02x?}",
                &before.vector[r][..width]
            ));
        }
    }

    if host.avx512 && mask != shared.mask {
        differences.push(format!("k {mask:x?} want {:x?}", shared.mask));
    }

    if mmx_after != shared.mmx {
        differences.push(format!("mm {mmx_after:x?} want {:x?}", shared.mmx));
    }

    let compared = (Flags::STATUS | Flags::DF) & !unspecified(sem, enc, &c.operands, &before);

    if flags_after & compared != shared.flags & compared {
        differences.push(format!(
            "flags {flags_after:#x} want {:#x} was {:#x}",
            shared.flags & compared,
            before.flags
        ));
    }

    if c.window.bytes != scratch.0 {
        let at = (0..BUFFER)
            .find(|&i| c.window.bytes[i] != scratch.0[i])
            .unwrap();

        differences.push(format!(
            "memory at {at}: {:02x?} want {:02x?}",
            &c.window.bytes[at..(at + 16).min(BUFFER)],
            &scratch.0[at..(at + 16).min(BUFFER)]
        ));
    }

    if !differences.is_empty() {
        differences.truncate(2);
        let name = instruction.name.clone();

        wrong.entry(name.clone()).or_insert_with(|| {
            format!(
                "{name} size {size} length {length} {:?} {:?} mask {:?} W{}: {}",
                enc.space,
                c.operands,
                c.mask,
                u8::from(enc.w == W::W1),
                differences.join("; ")
            )
        });
    }

    true
}

/// Whether two results differ only in which `NaN` they hold.
fn same_nans(a: &[u8], b: &[u8], double: bool) -> bool {
    let size = if double {
        8
    } else {
        4
    };
    let nan = |c: &[u8]| {
        if double {
            f64::from_le_bytes(c.try_into().unwrap()).is_nan()
        } else {
            f32::from_le_bytes(c.try_into().unwrap()).is_nan()
        }
    };

    a.chunks(size)
        .zip(b.chunks(size))
        .all(|(x, y)| x == y || nan(x) && nan(y))
}

/// Whether two results differ only by the slack `rcp` and `rsqrt` have.
fn close(a: &[u8], b: &[u8], double: bool) -> bool {
    let near = |x: f64, y: f64| {
        x.to_bits() == y.to_bits() || x.is_nan() && y.is_nan() || (x - y).abs() <= y.abs() * 0.000_5
    };

    if double {
        a.chunks(8).zip(b.chunks(8)).all(|(x, y)| {
            let [x, y] = [x, y].map(|c| f64::from_le_bytes(c.try_into().unwrap()));
            near(x, y)
        })
    } else {
        a.chunks(4).zip(b.chunks(4)).all(|(x, y)| {
            let [x, y] = [x, y].map(|c| f64::from(f32::from_le_bytes(c.try_into().unwrap())));
            near(x, y)
        })
    }
}
