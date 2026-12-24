//! Which memory accesses fault: every encoding with a memory operand, run by the processor and
//! by `jaic_isa::x64::run` at the end of a mapped page and at unaligned addresses. Both must
//! fault or both must complete, and a store must leave the same bytes. Run with
//! `cargo test -p jaic-asm --test x64_isa_faults -- --include-ignored`.
#![cfg(all(target_arch = "x86_64", target_os = "linux"))]
#![allow(
    unsafe_code,
    reason = "the test runs machine code in a child process and sees whether it faults"
)]
#![allow(
    clippy::disallowed_methods,
    reason = "the bytes are x86's own, on an x86 host"
)]

use std::collections::{BTreeMap, BTreeSet};

use jaic_asm::x64::table::{Address, Insn, Operand, encode};
use jaic_isa::x64::{
    Arg, Class, Enc, Fault, Instruction, Layout, Masking, Memory, Op, Sem, Space, State, VOp, XOp,
    broadcast_element, instructions, lengths, masking, operands, run, sizes,
};

const PAGE: usize = 4096;

/// A page shared with children, followed by one nothing may touch.
struct Pages {
    data: *mut u8,
    code: *mut u8,
}

impl Pages {
    fn new() -> Pages {
        use rustix::mm::{MapFlags, MprotectFlags, ProtFlags, mmap_anonymous, mprotect};
        use rustix::process::{DumpableBehavior, set_dumpable_behavior};

        // Thousands of the children fault, and a system that collects core dumps would write one
        // for each: it takes far longer than the cases themselves.
        set_dumpable_behavior(DumpableBehavior::NotDumpable).expect("turn core dumps off");

        let map = |bytes, prot, flags| {
            // SAFETY: a fresh anonymous mapping.
            unsafe { mmap_anonymous(std::ptr::null_mut(), bytes, prot, flags) }
                .expect("map a page")
                .cast::<u8>()
        };
        let data = map(
            2 * PAGE,
            ProtFlags::READ | ProtFlags::WRITE,
            MapFlags::SHARED,
        );

        // SAFETY: the second page of the mapping above.
        unsafe { mprotect(data.add(PAGE).cast(), PAGE, MprotectFlags::empty()) }
            .expect("protect the guard page");
        let code = map(
            PAGE,
            ProtFlags::READ | ProtFlags::WRITE | ProtFlags::EXEC,
            MapFlags::PRIVATE,
        );

        Pages {
            data,
            code,
        }
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: the first page is mapped readable and writable, and no child is running.
        unsafe { std::slice::from_raw_parts_mut(self.data, PAGE) }
    }

    /// Runs `code` in a child. `false` when the processor faulted on memory, an error for any
    /// other signal.
    fn completes(&mut self, code: &[u8]) -> Result<bool, i32> {
        unsafe extern "C" {
            fn fork() -> i32;
            fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
            fn _exit(status: i32) -> !;
        }

        assert!(code.len() <= PAGE);
        // SAFETY: the code page is ours; the code is a complete `sysv64` function that changes
        // only registers the convention lets it. The child does nothing but call it and exit.
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), self.code, code.len());

            let child = fork();

            assert!(child >= 0, "fork");

            if child == 0 {
                let f: extern "sysv64" fn() = std::mem::transmute(self.code);

                f();
                _exit(0);
            }

            let mut status = 0;

            assert_eq!(waitpid(child, &raw mut status, 0), child);

            // SIGBUS and SIGSEGV are what a bad access raises.
            match status & 0x7f {
                0 => Ok(true),
                7 | 11 => Ok(false),
                signal => Err(signal),
            }
        }
    }
}

struct Window<'a> {
    base: u64,
    bytes: &'a mut [u8],
}

impl Memory for Window<'_> {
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

impl Window<'_> {
    fn range(&self, address: u64, length: usize) -> Result<std::ops::Range<usize>, Fault> {
        usize::try_from(address.wrapping_sub(self.base))
            .ok()
            .filter(|&at| at + length <= self.bytes.len())
            .map(|at| at..at + length)
            .ok_or(Fault::Memory(address))
    }
}

/// xorshift64*.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
}

fn vendor_is_amd() -> bool {
    // `cpuid` leaf 0 spells the vendor in ebx, edx, ecx.
    let leaf = std::arch::x86_64::__cpuid(0);

    [leaf.ebx, leaf.edx, leaf.ecx] == [*b"Auth", *b"enti", *b"cAMD"].map(u32::from_le_bytes)
}

fn supported(enc: &Enc) -> bool {
    macro_rules! has {
        ($($name:tt),+) => {
            $(std::arch::is_x86_feature_detected!($name))&&+
        };
    }

    match enc.space {
        Space::Evex => has!("avx512f", "avx512bw", "avx512vl", "avx512dq"),
        Space::Vex => has!("avx2", "fma", "aes", "vaes", "gfni", "vpclmulqdq"),
        Space::Legacy => has!("sse4.2", "aes", "gfni", "movbe", "bmi2"),
    }
}

/// Instructions that do more than access their memory operand.
fn skipped(sem: Sem, enc: &Enc) -> bool {
    enc.layout == Layout::Vsib
        || enc.layout == Layout::Str
        || match sem {
            Sem::Core(op) => matches!(op, Op::Lea | Op::Int3 | Op::Syscall),
            Sem::Scalar(op) => matches!(
                op,
                XOp::Div(_) | XOp::Int | XOp::Ldmxcsr | XOp::Stmxcsr | XOp::Hint | XOp::Xlat
            ),
            _ => false,
        }
}

/// What one case sets up.
struct Setup {
    address: u64,
    mask: Option<u64>,
    /// The bytes of `xmm1`/`ymm1`, a `maskmov`'s selector.
    selector: [u8; 32],
}

/// `movabs reg, value`.
fn load(out: &mut Vec<u8>, register: u8, value: u64) {
    out.extend([0x48 | u8::from(register >= 8), 0xb8 | (register & 7)]);
    out.extend(value.to_le_bytes());
}

/// The function a child runs.
fn harness(setup: &Setup, selector_at: u64, bytes: &[u8]) -> Vec<u8> {
    // `vzeroall`, `kxorq k2, k2, k2` and clear flags: what the evaluator starts from.
    let mut out = vec![0xc5, 0xfc, 0x77];

    out.extend([0x68, 0x02, 0x02, 0x00, 0x00, 0x9d]);

    if std::arch::is_x86_feature_detected!("avx512bw") {
        out.extend([0xc4, 0xe1, 0xec, 0x47, 0xd2]);
    }

    if let Some(mask) = setup.mask {
        load(&mut out, 0, mask);
        // kmovq k1, rax
        out.extend([0xc4, 0xe1, 0xfb, 0x92, 0xc8]);
    }

    load(&mut out, 0, selector_at);
    // vmovdqu ymm1, [rax]
    out.extend([0xc5, 0xfe, 0x6f, 0x08]);
    load(&mut out, 6, setup.address);

    for register in [0, 1, 2, 8] {
        load(&mut out, register, 1);
    }

    out.extend_from_slice(bytes);
    out.push(0xc3);
    out
}

/// Operands for an encoding, the memory one at `rsi`. Vector operand 1 is `ymm1`.
fn choose(shape: &[Arg]) -> Vec<Operand> {
    let address = Address {
        base: Some(6),
        index: None,
        disp: 0,
        rip: false,
    };
    let mut vector = 0;
    let gprs = [0, 2, 8];
    let mut gpr = 0;

    shape
        .iter()
        .map(|&arg| match arg {
            Arg::Reg(Class::Gpr, _) | Arg::RegMem(Class::Gpr, ..)
                if !matches!(arg, Arg::RegMem(..)) =>
            {
                gpr += 1;
                Operand::Gpr(gprs[gpr - 1])
            }
            Arg::Reg(Class::Vec, _) => {
                vector += 1;
                Operand::Vec(vector - 1)
            }
            Arg::Reg(Class::Mask, _) => Operand::Mask(2),
            Arg::RegMem(..) | Arg::Mem(_) | Arg::Vsib(..) => Operand::Mem(address),
            Arg::Reg(Class::Gpr, _) => Operand::Gpr(0),
            Arg::Cl => Operand::Gpr(1),
            Arg::One | Arg::Imm(_) => Operand::Imm(1),
        })
        .collect()
}

struct Probe {
    pages: Pages,
    rng: Rng,
    ran: u32,
    wrong: BTreeMap<String, String>,
}

impl Probe {
    fn run(&mut self, insn: &Insn<'_>, setup: &Setup, what: &str) {
        let base = self.pages.data as u64;
        let mut fill = [0; PAGE];

        for chunk in fill.chunks_mut(8) {
            chunk.copy_from_slice(&self.rng.next().to_le_bytes());
        }

        fill[..32].copy_from_slice(&setup.selector);

        let mut mirror = fill;
        let mut window = Window {
            base,
            bytes: &mut mirror,
        };
        let mut state = State::new(&mut window);

        state.gpr[6] = setup.address;

        for register in [0, 1, 2, 8] {
            state.gpr[register] = 1;
        }

        state.vector[1][..32].copy_from_slice(&setup.selector);
        state.mask[1] = setup.mask.unwrap_or(0);

        let outcome = run(insn, &mut state);

        self.pages.bytes().copy_from_slice(&fill);
        let code = harness(setup, base, &encode(insn));
        let completed = match self.pages.completes(&code) {
            Ok(completed) => completed,
            Err(signal) => {
                let name = &insn.instruction.name;
                let note = format!("{name} {:?}: signal {signal}: {code:02x?}", insn.operands);

                self.wrong.entry(format!("{name} signal")).or_insert(note);

                return;
            }
        };

        self.ran += 1;

        let evaluator = match outcome {
            Ok(()) => true,
            Err(Fault::Memory(_) | Fault::Unaligned(_)) => false,
            Err(fault) => panic!("{}: {fault:?}", insn.instruction.name),
        };
        // The one place the vendors' manuals differ: Intel's SHA instructions fault on an
        // operand that is not 16-byte aligned (exception class 4), AMD's list no such fault. The
        // evaluator faults, as a program that runs on both must not rely on completing.
        let amd_completes = matches!(insn.instruction.sem(), Sem::Vector(VOp::Sha(_)))
            && matches!(outcome, Err(Fault::Unaligned(_)))
            && vendor_is_amd();
        let expected = evaluator || amd_completes;
        let name = &insn.instruction.name;
        let note = || {
            format!(
                "{name} {:?} {what}: processor {}, evaluator {outcome:?} (offset {}, mask {:?})",
                insn.operands,
                if completed {
                    "completes"
                } else {
                    "faults"
                },
                setup.address - base,
                setup.mask,
            )
        };

        // What a faulting instruction stored before faulting is not compared.
        if expected != completed || evaluator && self.pages.bytes()[..] != mirror[..] {
            self.wrong
                .entry(format!("{name} {what}"))
                .or_insert_with(note);
        }
    }

    /// Lanes past the end of the page, unselected and selected.
    fn masked(&mut self, instruction: &'static Instruction, enc: &'static Enc, size: u16) {
        let sem = instruction.sem();
        let shape = operands(sem, enc);

        for &length in lengths(sem, enc) {
            let ops = choose(&shape);

            if !ops.iter().any(|o| matches!(o, Operand::Mem(_))) {
                return;
            }

            for element in [1u16, 2, 4, 8] {
                for round in 0..6 {
                    // So many bytes of the operand are inside the page.
                    let inside =
                        (self.rng.next() % u64::from(length / element) + 1) * u64::from(element);
                    let lanes = inside / u64::from(element);
                    let all = if lanes >= 64 {
                        u64::MAX
                    } else {
                        (1 << lanes) - 1
                    };
                    let past = round == 5;
                    let mask = self.rng.next() & all | u64::from(past) << lanes.min(63);
                    let base = self.pages.data as u64;
                    let mut selector = [0; 32];

                    for (i, byte) in selector.iter_mut().enumerate() {
                        let lane = i / usize::from(element);

                        *byte = if mask >> lane & 1 != 0 {
                            0xff
                        } else {
                            0
                        };
                    }

                    let insn = Insn {
                        instruction,
                        enc,
                        operands: &ops,
                        size,
                        length,
                        mask: (enc.space == Space::Evex).then_some((1, false)),
                        broadcast: false,
                        round: None,
                    };
                    let setup = Setup {
                        address: base + PAGE as u64 - inside,
                        mask: (enc.space == Space::Evex).then_some(mask),
                        selector,
                    };

                    self.run(&insn, &setup, "masked");

                    if broadcast_element(sem, enc) == element {
                        let insn = Insn {
                            broadcast: true,
                            ..insn
                        };
                        let setup = Setup {
                            address: base + PAGE as u64 - u64::from(element) * u64::from(round < 4),
                            ..setup
                        };

                        self.run(&insn, &setup, "broadcast");
                    }
                }
            }
        }
    }

    /// Addresses that are not a multiple of the operand's size.
    fn unaligned(&mut self, instruction: &'static Instruction, enc: &'static Enc, size: u16) {
        let sem = instruction.sem();
        let shape = operands(sem, enc);

        for &length in lengths(sem, enc) {
            let ops = choose(&shape);

            if !ops.iter().any(|o| matches!(o, Operand::Mem(_))) {
                return;
            }

            for offset in [1024, 1025, 1028, 1032, 1040, 1056] {
                let insn = Insn {
                    instruction,
                    enc,
                    operands: &ops,
                    size,
                    length,
                    mask: None,
                    broadcast: false,
                    round: None,
                };
                let setup = Setup {
                    address: self.pages.data as u64 + offset,
                    mask: None,
                    selector: [0xff; 32],
                };

                self.run(&insn, &setup, "unaligned");
            }
        }
    }
}

#[test]
#[ignore = "forks for every case; run with --include-ignored"]
fn the_processor_and_the_evaluator_fault_alike() {
    let mut probe = Probe {
        pages: Pages::new(),
        rng: Rng(0x9e37_79b9_7f4a_7c15),
        ran: 0,
        wrong: BTreeMap::new(),
    };
    let mut missing = BTreeSet::new();

    for instruction in instructions() {
        let sem = instruction.sem();

        for enc in instruction.encodings() {
            // No processor made since Knights Landing has AVX-512ER.
            if skipped(sem, enc) {
                continue;
            }

            if !supported(enc) {
                missing.insert(enc.feature);
                continue;
            }

            let shape = operands(sem, enc);
            let Some(&size) = sizes(sem, enc).last() else {
                continue;
            };

            // `lock` with a register destination is an invalid instruction.
            if instruction.name.starts_with("lock_")
                && !matches!(shape.first(), Some(Arg::Mem(_) | Arg::RegMem(..)))
            {
                continue;
            }

            probe.unaligned(instruction, enc, size);

            let takes_mask = masking(sem, enc) != Masking::None;
            let mask_move = matches!(sem, Sem::Vector(VOp::MaskMov(_)));

            if takes_mask || mask_move {
                probe.masked(instruction, enc, size);
            }
        }
    }

    println!(
        "{} cases ran; not on this processor: {missing:?}",
        probe.ran
    );
    assert!(
        probe.wrong.is_empty(),
        "{} differ:\n{}",
        probe.wrong.len(),
        probe
            .wrong
            .values()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
