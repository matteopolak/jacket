//! Every encoding of the `jaic-isa` arm64 table run twice from one random register file: by
//! the processor, from the bytes `encode` wrote, and by `jaic_isa::a64::run`. Registers,
//! flags and memory must agree. Encodings whose features this processor lacks are listed and
//! left out. On an arm64 machine: `cargo test -p jaic-asm --test a64_isa_hardware`.
#![cfg(all(target_arch = "aarch64", any(target_os = "linux", target_os = "macos")))]
#![allow(
    unsafe_code,
    reason = "the test writes machine code to a page and calls it"
)]
#![allow(
    clippy::disallowed_methods,
    reason = "the bytes are arm64's own, on an arm64 host"
)]
mod a64_isa_cases;

use std::collections::{BTreeMap, BTreeSet};

use a64_isa_cases::{Rng, access_bytes, case};
use jaic_asm::a64::table::{Insn, encode, select, text};
use jaic_isa::Fault;
use jaic_isa::a64::{
    Enc, Instruction, Layout, Memory, Operand, Sem, Size, State, instructions, named, run,
};

const BUFFER: usize = 4096;

/// The registers as the generated code loads and stores them.
#[repr(C, align(16))]
#[derive(Clone)]
struct Cpu {
    vector: [[u8; 16]; 32],
    gpr: [u64; 31],
    flags: u64,
}

#[repr(C, align(64))]
struct Scratch([u8; BUFFER]);

mod page {
    //! An executable page. Apple maps one writable or executable, never both.
    #[cfg(target_os = "macos")]
    unsafe extern "C" {
        fn pthread_jit_write_protect_np(enabled: i32);
        fn sys_icache_invalidate(start: *mut u8, len: usize);
    }

    #[cfg(target_os = "linux")]
    unsafe extern "C" {
        fn __clear_cache(start: *mut u8, end: *mut u8);
    }

    unsafe extern "C" {
        fn mmap(at: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut u8;
    }

    const BYTES: usize = 1 << 16;

    pub(super) struct Page(*mut u8);

    impl Page {
        pub(super) fn new() -> Page {
            let (private_anonymous, jit) = if cfg!(target_os = "macos") {
                (0x1002, 0x800)
            } else {
                (0x22, 0)
            };
            // SAFETY: a fresh anonymous mapping, readable, writable and executable.
            let at = unsafe {
                mmap(
                    std::ptr::null_mut(),
                    BYTES,
                    7,
                    private_anonymous | jit,
                    -1,
                    0,
                )
            };

            assert!(at.addr() != usize::MAX, "map an executable page");
            Page(at)
        }

        /// Runs `code`, a function of one pointer.
        pub(super) fn call(&mut self, code: &[u32], argument: *mut u8) {
            let length = code.len() * 4;

            assert!(length <= BYTES);
            // SAFETY: the page is ours and large enough; the code is a complete function that
            // saves what the calling convention says it must.
            unsafe {
                #[cfg(target_os = "macos")]
                pthread_jit_write_protect_np(0);
                std::ptr::copy_nonoverlapping(code.as_ptr().cast::<u8>(), self.0, length);
                #[cfg(target_os = "macos")]
                {
                    pthread_jit_write_protect_np(1);
                    sys_icache_invalidate(self.0, length);
                }
                #[cfg(target_os = "linux")]
                __clear_cache(self.0, self.0.add(length));
                let f: extern "C" fn(*mut u8) = std::mem::transmute(self.0);

                f(argument);
            }
        }
    }
}

/// One table instruction, for the harness's own loads and stores.
fn emit(out: &mut Vec<u32>, name: &str, size: Size, operands: &[Operand]) {
    let instruction = named(name).unwrap();
    let (_, word) = select(instruction, operands, size).unwrap();

    out.push(word);
}

fn at(base: u8, offset: usize) -> Operand {
    Operand::Mem(Memory {
        base,
        index: None,
        offset: i32::try_from(offset).unwrap(),
    })
}

/// A function of a `*mut Cpu` that loads the registers, runs `instruction` and stores them.
fn harness(cpu: u64, instruction: u32) -> Vec<u32> {
    use std::mem::offset_of;

    let gpr = |r: u8| offset_of!(Cpu, gpr) + usize::from(r) * 8;
    let vector = |r: u8| offset_of!(Cpu, vector) + usize::from(r) * 16;
    let mut out = vec![
        // Push x29, x30, x19 to x28 and d8 to d15.
        0xa9bf_7bfd,
        0xa9bf_53f3,
        0xa9bf_5bf5,
        0xa9bf_63f7,
        0xa9bf_6bf9,
        0xa9bf_73fb,
        0x6dbf_27e8,
        0x6dbf_2fea,
        0x6dbf_37ec,
        0x6dbf_3fee,
    ];

    for r in 0..32 {
        emit(
            &mut out,
            "ldr",
            Size::Q,
            &[Operand::Vec(r), at(0, vector(r))],
        );
    }

    let x = |r| Operand::Gpr(r);

    emit(
        &mut out,
        "ldr",
        Size::X,
        &[x(1), at(0, offset_of!(Cpu, flags))],
    );
    // msr nzcv, x1
    out.push(0xd51b_4201);

    // x18 belongs to the platform. x0 last: it holds the pointer.
    for r in (1..31).filter(|&r| r != 18) {
        emit(&mut out, "ldr", Size::X, &[x(r), at(0, gpr(r))]);
    }

    emit(&mut out, "ldr", Size::X, &[x(0), at(0, gpr(0))]);

    out.push(instruction);

    // str x0, [sp, #-16]!
    out.push(0xf81f_0fe0);

    for part in 0..4u8 {
        let value = i64::try_from(cpu >> (part * 16) & 0xffff).unwrap();
        let name = if part == 0 {
            "movz"
        } else {
            "movk"
        };
        let mut operands = vec![x(0), Operand::Imm(value)];

        if part != 0 {
            operands.push(Operand::Shift(0, part * 16));
        }

        emit(&mut out, name, Size::X, &operands);
    }

    for r in (1..31).filter(|&r| r != 18) {
        emit(&mut out, "str", Size::X, &[x(r), at(0, gpr(r))]);
    }

    // mrs x1, nzcv; ldr x2, [sp], #16
    out.push(0xd53b_4201);
    emit(
        &mut out,
        "str",
        Size::X,
        &[x(1), at(0, offset_of!(Cpu, flags))],
    );
    out.push(0xf841_07e2);
    emit(&mut out, "str", Size::X, &[x(2), at(0, gpr(0))]);

    for r in 0..32 {
        emit(
            &mut out,
            "str",
            Size::Q,
            &[Operand::Vec(r), at(0, vector(r))],
        );
    }

    out.extend([
        0x6cc1_3fee,
        0x6cc1_37ec,
        0x6cc1_2fea,
        0x6cc1_27e8,
        0xa8c1_73fb,
        0xa8c1_6bf9,
        0xa8c1_63f7,
        0xa8c1_5bf5,
        0xa8c1_53f3,
        0xa8c1_7bfd,
        0xd65f_03c0,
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
        usize::try_from(address.wrapping_sub(self.base))
            .ok()
            .filter(|&at| at + length <= BUFFER)
            .map(|at| at..at + length)
            .ok_or(Fault::Memory(address))
    }
}

impl jaic_isa::Memory for Window {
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

/// Whether the processor has the features an encoding names.
fn supported(features: &str) -> bool {
    macro_rules! has {
        ($name:tt) => {
            std::arch::is_aarch64_feature_detected!($name)
        };
    }

    features.split_whitespace().all(|feature| match feature {
        "AdvSIMD" | "FP" => has!("neon"),
        "CRC32" => has!("crc"),
        "AES" => has!("aes"),
        "PMULL" => has!("pmull"),
        "SHA1" | "SHA256" => has!("sha2"),
        "SHA512" | "SHA3" => has!("sha3"),
        "LSE" => has!("lse"),
        _ => false,
    })
}

/// Bytes that are often interesting: special floats, small and edge integers.
fn fill(rng: &mut Rng, out: &mut [u8]) {
    for chunk in out.chunks_mut(8) {
        let value = match rng.below(12) {
            0 => 0,
            1 => u64::MAX,
            2 => 0x7ff0_0000_0000_0000 | rng.below(2) << 63,
            3 => 0x7ff8_0000_0000_0001 | rng.below(2) << 63,
            // A signalling and a quiet single.
            4 => 0x7f80_0001_7fc0_0002,
            5 => 0x3f80_0000_bf00_0000,
            6 => 0x0000_0001_8000_0000,
            7 => rng.below(256) * 0x0101_0101_0101_0101,
            8 => 0x8000_7fff_0080_ff7f,
            9 => u64::from(((rng.below(2000) as f32 - 1000.0) / 7.0).to_bits()) * 0x1_0000_0001,
            10 => ((rng.below(2_000_000) as f64 - 1_000_000.0) / 13.0).to_bits(),
            _ => rng.next(),
        };

        chunk.copy_from_slice(&value.to_le_bytes()[..chunk.len()]);
    }
}

struct Case {
    cpu: Box<Cpu>,
    window: Box<Window>,
    operands: Vec<Operand>,
}

fn make(
    rng: &mut Rng,
    scratch: u64,
    instruction: &'static Instruction,
    enc: &'static Enc,
    size: Size,
    round: usize,
) -> Case {
    let mut cpu = Box::new(Cpu {
        vector: [[0; 16]; 32],
        gpr: [0; 31],
        flags: rng.next() & 0xf000_0000,
    });
    let mut window = Box::new(Window {
        base: scratch,
        bytes: [0; BUFFER],
    });

    fill(rng, &mut window.bytes);

    for v in &mut cpu.vector {
        fill(rng, v);
    }

    for r in &mut cpu.gpr {
        let mut bytes = [0; 8];

        fill(rng, &mut bytes);
        *r = u64::from_le_bytes(bytes);
    }

    let operands = case(rng, instruction, enc, size, round);
    let sem = instruction.sem;

    // A memory operand points into the buffer, aligned for the atomics.
    if let Some(&Operand::Mem(m)) = operands.iter().find(|o| matches!(o, Operand::Mem(_))) {
        let bytes = access_bytes(instruction, size);

        cpu.gpr[usize::from(m.base)] = scratch + 2048;

        if let Some((index, _)) = m.index {
            // Scaled by a `q` register's size it must stay inside the buffer.
            cpu.gpr[usize::from(index)] = rng.below(12) * 8;
        }

        // Half the compare-and-swaps succeed.
        if matches!(sem, Sem::Cas(_))
            && rng.below(2) == 0
            && let Operand::Gpr(s) = operands[0]
            && s != m.base
        {
            let mut old = [0; 8];

            old[..bytes].copy_from_slice(&window.bytes[2048..2048 + bytes]);
            cpu.gpr[usize::from(s)] = u64::from_le_bytes(old);
        }
    }

    // Byte lookups that land in the table as often as not.
    if matches!(
        enc.layout,
        Layout::Table1 | Layout::Table2 | Layout::Table3 | Layout::Table4
    ) && let Some(&Operand::Vec(indices)) = operands.last()
    {
        for byte in &mut cpu.vector[usize::from(indices)] {
            *byte = u8::try_from(rng.below(80)).unwrap();
        }
    }

    Case {
        cpu,
        window,
        operands,
    }
}

#[test]
fn the_processor_and_the_evaluator_agree() {
    let mut page = page::Page::new();
    let mut scratch = Box::new(Scratch([0; BUFFER]));
    let mut shared = Box::new(Cpu {
        vector: [[0; 16]; 32],
        gpr: [0; 31],
        flags: 0,
    });
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut missing = BTreeSet::new();
    let mut wrong = BTreeMap::new();
    let mut ran = 0u32;

    for instruction in instructions() {
        for enc in instruction.encodings {
            if !supported(enc.code.features) {
                missing.insert(enc.code.features);
                continue;
            }

            for size in enc.sizes.iter() {
                for round in 0..64 {
                    let base = scratch.0.as_mut_ptr() as u64;
                    let c = make(&mut rng, base, instruction, enc, size, round);

                    check(
                        &mut page,
                        &mut scratch,
                        &mut shared,
                        instruction,
                        enc,
                        size,
                        c,
                        &mut wrong,
                    );
                    ran += 1;
                }
            }
        }
    }

    println!("{ran} cases ran; not on this processor: {missing:?}");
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
}

#[expect(clippy::too_many_arguments, reason = "the loop's state")]
fn check(
    page: &mut page::Page,
    scratch: &mut Scratch,
    shared: &mut Cpu,
    instruction: &'static Instruction,
    enc: &'static Enc,
    size: Size,
    mut c: Case,
    wrong: &mut BTreeMap<&'static str, String>,
) {
    let insn = Insn {
        instruction,
        enc,
        operands: &c.operands,
        size,
    };
    let word = encode(&insn).expect("the case fits its encoding");
    let before = c.cpu.clone();
    let initial = c.window.bytes;
    let mut state = State::new(&mut *c.window);

    state.gpr = before.gpr;
    state.vector = before.vector;
    state.flags = before.flags;

    let outcome = run(&insn, &mut state);
    let (gpr, vector, flags) = (state.gpr, state.vector, state.flags);

    if let Err(fault) = outcome {
        wrong
            .entry(instruction.name)
            .or_insert_with(|| format!("{}: {fault:?}", text(&insn)));
        return;
    }

    *shared = (*before).clone();
    scratch.0 = initial;
    let pointer = std::ptr::from_mut(shared);

    page.call(&harness(pointer as u64, word), pointer.cast());

    let mut differences = Vec::new();

    for r in (0..31).filter(|&r| r != 18) {
        if shared.gpr[r] != gpr[r] {
            differences.push(format!(
                "x{r} {:#x} want {:#x} was {:#x}",
                gpr[r], shared.gpr[r], before.gpr[r]
            ));
        }
    }

    for r in 0..32 {
        if shared.vector[r] != vector[r] {
            differences.push(format!(
                "v{r} {:02x?} want {:02x?} was {:02x?}",
                vector[r], shared.vector[r], before.vector[r]
            ));
        }
    }

    if shared.flags != flags {
        differences.push(format!(
            "flags {flags:#x} want {:#x} was {:#x}",
            shared.flags, before.flags
        ));
    }

    if c.window.bytes != scratch.0 {
        let at = (0..BUFFER)
            .find(|&i| c.window.bytes[i] != scratch.0[i])
            .unwrap_or(0);

        differences.push(format!(
            "memory at {at}: {:02x?} want {:02x?}",
            &c.window.bytes[at..(at + 8).min(BUFFER)],
            &scratch.0[at..(at + 8).min(BUFFER)]
        ));
    }

    if !differences.is_empty() {
        // Say what the sources held: it is what a reader needs.
        let sources: Vec<_> = c
            .operands
            .iter()
            .filter_map(|&o| match o {
                Operand::Vec(r) => Some(format!("v{r}={:02x?}", before.vector[usize::from(r)])),
                Operand::Gpr(r) if r < 31 => {
                    Some(format!("x{r}={:#x}", before.gpr[usize::from(r)]))
                }
                _ => None,
            })
            .collect();

        differences.truncate(2);
        wrong.entry(instruction.name).or_insert_with(|| {
            format!(
                "{}: {} | {}",
                text(&insn),
                differences.join("; "),
                sources.join(" ")
            )
        });
    }
}
