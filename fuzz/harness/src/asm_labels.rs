//! The label fixups of the `direct` backend's binary encoders (`crates/jaic-asm/src/buf.rs`) on a
//! random function the input writes: branches of every form to labels bound before and after
//! them, with filler between. Resolving must either fail for a reason that holds (a label used and
//! never bound, a branch out of reach) or leave every branch field decoding to its label's
//! position and every other byte as it was.
use jaic_asm::{AsmError, Code, CodeBuf, FixupKind, Label, a64, x64};

/// A branch the input wrote: where its field is, how it is patched and what it names.
struct Branch {
    at: u32,
    kind: FixupKind,
    label: Label,
}

/// Reads the input a byte at a time; past its end every read is zero.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn next(&mut self) -> u8 {
        let Some((&b, rest)) = self.0.split_first() else {
            return 0;
        };

        self.0 = rest;
        b
    }

    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.next(), self.next()])
    }
}

/// The signed value in the low `bits` of `v`.
fn signed(v: u32, bits: u32) -> i64 {
    i64::from((v << (32 - bits)) as i32 >> (32 - bits))
}

/// The distance in bytes an arm64 instruction's field encodes, as the architecture reads it.
fn a64_delta(word: u32, kind: FixupKind) -> i64 {
    match kind {
        FixupKind::Imm26 => signed(word & 0x03ff_ffff, 26) * 4,
        FixupKind::Imm19 => signed((word >> 5) & 0x7_ffff, 19) * 4,
        FixupKind::Imm14 => signed((word >> 5) & 0x3fff, 14) * 4,
        FixupKind::Adr21 => signed((((word >> 5) & 0x7_ffff) << 2) | ((word >> 29) & 3), 21),
        _ => unreachable!("not an arm64 fixup"),
    }
}

/// The bits of the instruction a fixup of `kind` writes.
fn a64_field(kind: FixupKind) -> u32 {
    match kind {
        FixupKind::Imm26 => 0x03ff_ffff,
        FixupKind::Imm19 => 0x7_ffff << 5,
        FixupKind::Imm14 => 0x3fff << 5,
        FixupKind::Adr21 => (3 << 29) | (0x7_ffff << 5),
        _ => unreachable!("not an arm64 fixup"),
    }
}

/// Whether a branch of `kind` at `at` cannot reach `target`.
fn out_of_reach(kind: FixupKind, at: u32, target: u32) -> bool {
    let delta = i64::from(target) - i64::from(at);
    let words = |bits: u32| delta % 4 != 0 || !(-(1i64 << (bits - 1))..1i64 << (bits - 1)).contains(&(delta / 4));

    match kind {
        FixupKind::Rel8 => !(-127..=128).contains(&delta),
        FixupKind::Rel32 => false,
        FixupKind::Imm26 => words(26),
        FixupKind::Imm19 => words(19),
        FixupKind::Imm14 => words(14),
        FixupKind::Adr21 => !(-(1 << 20)..1 << 20).contains(&delta),
    }
}

/// What a branch field must hold once `target` is known, read back from `bytes`; `before` is
/// the buffer as it was written, and everything outside the field must be unchanged.
fn check_branch(b: &Branch, target: u32, bytes: &[u8], before: &[u8]) {
    let at = b.at as usize;
    let delta = i64::from(target) - i64::from(b.at);

    match b.kind {
        FixupKind::Rel32 => {
            let field = i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());

            assert_eq!(i64::from(field), delta - 4, "a rel32 field at {at:#x}");
        }
        FixupKind::Rel8 => assert_eq!(i64::from(bytes[at] as i8), delta - 1, "a rel8 field at {at:#x}"),
        kind => {
            let word = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            let was = u32::from_le_bytes(before[at..at + 4].try_into().unwrap());

            assert_eq!(a64_delta(word, kind), delta, "the {kind:?} field at {at:#x}");
            assert_eq!(word & !a64_field(kind), was & !a64_field(kind), "bits outside the {kind:?} field at {at:#x}");
        }
    }
}

/// What `asm_labels` needs of an encoder besides [`Code`].
trait Encoder: Code + Default {
    const A64: bool;

    fn buf(&mut self) -> &mut CodeBuf;

    /// Writes branch form `form` to `to`.
    fn branch(&mut self, form: u8, to: Label) -> Branch;

    /// Filler of `n` units: bytes, or words for arm64.
    fn filler(&mut self, n: usize) {
        let nop: &[u8] = if Self::A64 { &[0x1f, 0x20, 0x03, 0xd5] } else { &[0x90] };

        self.buf().put(&nop.repeat(n));
    }
}

impl Encoder for x64::Asm {
    const A64: bool = false;

    fn buf(&mut self) -> &mut CodeBuf {
        &mut self.buf
    }

    fn branch(&mut self, form: u8, to: Label) -> Branch {
        let start = self.pos();

        match form % 3 {
            0 => {
                x64::Emit::jmp(self, to);
                Branch { at: start + 1, kind: FixupKind::Rel32, label: to }
            }
            1 => {
                x64::Emit::jcc(self, x64::Cond::Ne, to);
                Branch { at: start + 2, kind: FixupKind::Rel32, label: to }
            }
            _ => {
                self.buf.put_u8(0xeb);
                self.buf.fixup(start + 1, to, FixupKind::Rel8);
                self.buf.put_u8(0);
                Branch { at: start + 1, kind: FixupKind::Rel8, label: to }
            }
        }
    }
}

impl Encoder for a64::Asm {
    const A64: bool = true;

    fn buf(&mut self) -> &mut CodeBuf {
        &mut self.buf
    }

    fn branch(&mut self, form: u8, to: Label) -> Branch {
        let at = self.pos();
        let kind = match form % 5 {
            0 => {
                a64::Emit::b(self, to);
                FixupKind::Imm26
            }
            1 => {
                a64::Emit::b_cond(self, a64::Cond::Eq, to);
                FixupKind::Imm19
            }
            2 => {
                a64::Emit::cbz(self, a64::Size::X, a64::Gpr(1), to);
                FixupKind::Imm19
            }
            3 => {
                a64::Emit::tbz(self, a64::Gpr(2), 33, to);
                FixupKind::Imm14
            }
            _ => {
                a64::Emit::adr(self, a64::Gpr(3), to);
                FixupKind::Adr21
            }
        };

        Branch { at, kind, label: to }
    }
}

fn run<A: Encoder>(input: &mut Bytes<'_>) {
    let mut asm = A::default();
    let mut labels: Vec<Option<u32>> = Vec::new();
    let mut made: Vec<Label> = Vec::new();
    let mut branches: Vec<Branch> = Vec::new();

    for _ in 0..input.next() {
        let op = input.next();

        match op % 8 {
            0 => {
                made.push(asm.label());
                labels.push(None);
            }
            1 if !made.is_empty() => {
                let n = usize::from(input.next()) % made.len();

                if labels[n].is_none() {
                    asm.bind(made[n]);
                    labels[n] = Some(asm.pos());
                }
            }
            // Enough filler to put a branch out of reach of the shorter forms.
            2 => {
                let n = usize::from(input.u16()) << (input.next() % 6);

                asm.filler(n);
            }
            _ if made.is_empty() => {}
            _ => {
                let label = made[usize::from(input.next()) % made.len()];

                branches.push(asm.branch(op / 8, label));
            }
        }
    }

    let before = asm.buf().bytes().to_vec();

    match asm.resolve() {
        Ok(()) => {
            let after = asm.buf().bytes();

            assert_eq!(after.len(), before.len());

            for b in &branches {
                let target = labels[b.label.index() as usize].expect("resolving succeeded with a label that was never bound");

                assert!(
                    !out_of_reach(b.kind, b.at, target),
                    "{:?} at {:#x} to {target:#x} is out of reach, yet it resolved",
                    b.kind,
                    b.at
                );
                check_branch(b, target, after, &before);
            }
        }
        Err(AsmError::Unbound(label)) => {
            assert!(labels[label.index() as usize].is_none(), "label {} is bound, yet reported unbound", label.index());
            assert!(branches.iter().any(|b| b.label == label), "label {} is unused, yet reported unbound", label.index());
        }
        Err(AsmError::OutOfRange { at, label }) => {
            let target = labels[label.index() as usize].expect("a branch is out of reach of a label that was never bound");
            let b = branches.iter().find(|b| b.at == at && b.label == label).expect("the branch it names");

            assert!(out_of_reach(b.kind, at, target), "{:?} at {at:#x} to {target:#x} is in reach, yet it was refused", b.kind);
        }
    }
}

pub fn asm_labels(data: &[u8]) {
    let mut input = Bytes(data);

    if input.next() & 1 == 0 {
        run::<x64::Asm>(&mut input);
    } else {
        run::<a64::Asm>(&mut input);
    }
}
