//! The bytes, labels, fixups and relocations of one function.
#![allow(
    clippy::disallowed_methods,
    reason = "machine code is little-endian whatever the host is"
)]

use jaic_object::{RelocKind, SymId};

/// A position in a function's code that branches can name before it is known.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Label(u32);

impl Label {
    /// The label made `n`th by a buffer or text emitter.
    pub(crate) fn new(n: u32) -> Label {
        Label(n)
    }

    /// The number of this label in its emitter.
    pub fn index(self) -> u32 {
        self.0
    }
}

/// A relocation against a symbol: the field at code offset `at`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CodeReloc {
    pub at: u32,
    pub kind: RelocKind,
    pub sym: SymId,
    pub addend: i64,
}

/// Why a function's labels could not be resolved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AsmError {
    /// A label was used and never bound.
    Unbound(Label),
    /// A branch or literal cannot reach its label (arm64 conditional: 1 MiB; unconditional: 128 MiB).
    OutOfRange {
        at: u32,
        label: Label,
    },
}

impl std::fmt::Display for AsmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AsmError::Unbound(l) => write!(f, "label {} is used but never bound", l.0),
            AsmError::OutOfRange {
                at,
                label,
            } => {
                write!(f, "the branch at {at:#x} cannot reach label {}", label.0)
            }
        }
    }
}

impl std::error::Error for AsmError {
}

/// How a use of a label is patched once the label is bound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixupKind {
    /// A 4-byte little-endian field holding `target - (at + 4)`: x86-64 `jmp`, `jcc` and `call`.
    Rel32,
    /// A 1-byte field holding `target - (at + 1)`.
    Rel8,
    /// arm64 `b` and `bl`: a signed word offset in bits 0..26 of the instruction at `at`.
    Imm26,
    /// arm64 `b.cond`, `cbz`, `cbnz` and literal loads: a signed word offset in bits 5..24.
    Imm19,
    /// arm64 `tbz` and `tbnz`: a signed word offset in bits 5..19.
    Imm14,
    /// arm64 `adr`: a signed byte offset of 21 bits, the low two in bits 29..31, the rest in 5..24.
    Adr21,
}

#[derive(Clone, Copy)]
struct Fixup {
    at: u32,
    label: Label,
    kind: FixupKind,
}

/// The code of one function being written.
///
/// ```
/// use jaic_asm::{CodeBuf, FixupKind};
///
/// let mut b = CodeBuf::new();
/// let top = b.label();
/// b.bind(top);
/// b.put_u8(0x90);
/// b.put_u8(0xe9); // jmp top
/// b.fixup(b.pos(), top, FixupKind::Rel32);
/// b.put_u32(0);
/// b.resolve(0).unwrap();
/// assert_eq!(b.bytes(), [0x90, 0xe9, 0xfa, 0xff, 0xff, 0xff]);
/// ```
#[derive(Default)]
pub struct CodeBuf {
    bytes: Vec<u8>,
    /// The position each label is bound at, `u32::MAX` while it is not.
    labels: Vec<u32>,
    fixups: Vec<Fixup>,
    relocs: Vec<CodeReloc>,
}

impl CodeBuf {
    pub fn new() -> CodeBuf {
        CodeBuf::default()
    }

    /// Empties it and keeps the capacity.
    pub fn clear(&mut self) {
        self.bytes.clear();
        self.labels.clear();
        self.fixups.clear();
        self.relocs.clear();
    }

    /// The offset the next byte goes to.
    pub fn pos(&self) -> u32 {
        self.bytes.len() as u32
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn relocs(&self) -> &[CodeReloc] {
        &self.relocs
    }

    /// A new unbound label.
    pub fn label(&mut self) -> Label {
        self.labels.push(u32::MAX);
        Label(self.labels.len() as u32 - 1)
    }

    /// How many labels exist: the `mark` for [`CodeBuf::resolve`] at the start of a function.
    pub fn mark(&self) -> u32 {
        self.labels.len() as u32
    }

    /// Binds `label` to the current position.
    ///
    /// # Panics
    /// When it is already bound.
    pub fn bind(&mut self, label: Label) {
        let slot = &mut self.labels[label.0 as usize];

        assert_eq!(*slot, u32::MAX, "label {} is bound twice", label.0);
        *slot = self.bytes.len() as u32;
    }

    pub fn put_u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub fn put_u16(&mut self, v: u16) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn put_u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn put_u64(&mut self, v: u64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn put(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// [`CodeBuf::put_first`] for at most eight bytes.
    #[inline]
    pub fn put_first8(&mut self, bytes: &[u8; 8], len: usize) {
        debug_assert!(len <= 8);
        let end = self.bytes.len() + len;

        self.bytes.extend_from_slice(bytes);
        self.bytes.truncate(end);
    }

    /// Puts the first `len` of `bytes`: all sixteen are copied at once, then the rest dropped, which
    /// costs less than copying a length only known at run time.
    pub fn put_first(&mut self, bytes: &[u8; 16], len: usize) {
        debug_assert!(len <= 16);
        let end = self.bytes.len() + len;

        self.bytes.extend_from_slice(bytes);
        self.bytes.truncate(end);
    }

    /// Overwrites the four bytes at `at`.
    pub fn patch_u32(&mut self, at: u32, value: u32) {
        let at = at as usize;

        self.bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// Reads back the four bytes at `at`.
    pub fn read_u32(&self, at: u32) -> u32 {
        let at = at as usize;

        u32::from_le_bytes(self.bytes[at..at + 4].try_into().expect("four bytes"))
    }

    /// Records that the field at `at` refers to `label`, patched by [`CodeBuf::resolve`]. For
    /// [`FixupKind::Imm26`] and its kind, `at` is the instruction's offset.
    pub fn fixup(&mut self, at: u32, label: Label, kind: FixupKind) {
        self.fixups.push(Fixup {
            at,
            label,
            kind,
        });
    }

    /// Records a relocation of the field at `at`.
    pub fn reloc(&mut self, at: u32, kind: RelocKind, sym: SymId, addend: i64) {
        self.relocs.push(CodeReloc {
            at,
            kind,
            sym,
            addend,
        });
    }

    /// Resolves the fixups of labels made since `mark`. Called once per function.
    ///
    /// # Errors
    /// A label never bound, or out of reach of its branch.
    pub fn resolve(&mut self, mark: u32) -> Result<(), AsmError> {
        // Fixups of labels before `mark` belong to a function still being written. In place, so
        // the list keeps its room for the next function.
        let mut result = Ok(());

        for i in 0..self.fixups.len() {
            let f = self.fixups[i];

            if f.label.0 < mark {
                continue;
            }

            let target = self.labels[f.label.0 as usize];

            if target == u32::MAX {
                result = Err(AsmError::Unbound(f.label));
                break;
            }

            if let Err(e) = self.apply(&f, target) {
                result = Err(e);
                break;
            }
        }

        self.fixups.retain(|f| f.label.0 < mark);
        result
    }

    fn apply(&mut self, f: &Fixup, target: u32) -> Result<(), AsmError> {
        let at = f.at as usize;
        let out_of_range = AsmError::OutOfRange {
            at: f.at,
            label: f.label,
        };
        let delta = i64::from(target) - i64::from(f.at);

        match f.kind {
            FixupKind::Rel32 => {
                let v = delta - 4;

                self.bytes[at..at + 4].copy_from_slice(&(v as i32).to_le_bytes());
            }
            FixupKind::Rel8 => {
                let v = delta - 1;
                let v = i8::try_from(v).map_err(|_| out_of_range)?;

                self.bytes[at] = v as u8;
            }
            FixupKind::Adr21 => {
                if !(-(1 << 20)..1 << 20).contains(&delta) {
                    return Err(out_of_range);
                }

                let v = delta as u32;
                let insn = self.read_u32(f.at) & !((3 << 29) | (0x7_ffff << 5));

                self.patch_u32(f.at, insn | ((v & 3) << 29) | (((v >> 2) & 0x7_ffff) << 5));
            }
            FixupKind::Imm26 | FixupKind::Imm19 | FixupKind::Imm14 => {
                let (bits, shift) = match f.kind {
                    FixupKind::Imm26 => (26, 0),
                    FixupKind::Imm19 => (19, 5),
                    _ => (14, 5),
                };
                let words = delta / 4;
                let limit = 1i64 << (bits - 1);

                if delta % 4 != 0 || words < -limit || words >= limit {
                    return Err(out_of_range);
                }

                let mask = ((1u32 << bits) - 1) << shift;
                let insn = self.read_u32(f.at) & !mask;

                self.patch_u32(f.at, insn | (((words as u32) << shift) & mask));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forward_label_is_patched_when_resolved() {
        let mut b = CodeBuf::new();
        let end = b.label();

        b.put(&[0x0f, 0x84]); // je end
        b.fixup(b.pos(), end, FixupKind::Rel32);
        b.put_u32(0);
        b.put(&[0x90, 0x90]);
        b.bind(end);
        b.put_u8(0xc3);
        b.resolve(0).unwrap();
        assert_eq!(b.bytes(), [0x0f, 0x84, 2, 0, 0, 0, 0x90, 0x90, 0xc3]);
    }

    #[test]
    fn a_backward_label_is_negative() {
        let mut b = CodeBuf::new();
        let top = b.label();

        b.bind(top);
        b.put(&[0x90; 3]);
        b.put_u8(0xeb); // jmp top (rel8)
        b.fixup(b.pos(), top, FixupKind::Rel8);
        b.put_u8(0);
        b.resolve(0).unwrap();
        assert_eq!(b.bytes()[4], (-5i8) as u8);
    }

    #[test]
    fn an_unbound_label_is_an_error() {
        let mut b = CodeBuf::new();
        let l = b.label();

        b.fixup(0, l, FixupKind::Rel32);
        b.put_u32(0);
        assert_eq!(b.resolve(0), Err(AsmError::Unbound(l)));
    }

    #[test]
    fn rel8_out_of_range_is_reported() {
        let mut b = CodeBuf::new();
        let far = b.label();

        b.fixup(0, far, FixupKind::Rel8);
        b.put_u8(0);
        b.put(&[0x90; 200]);
        b.bind(far);
        assert_eq!(
            b.resolve(0),
            Err(AsmError::OutOfRange {
                at: 0,
                label: far
            })
        );
    }

    #[test]
    fn arm64_branch_fields_are_or_ed_into_the_instruction() {
        let mut b = CodeBuf::new();
        let l = b.label();

        b.put_u32(0x1400_0000); // b
        b.fixup(0, l, FixupKind::Imm26);
        b.put_u32(0x5400_0000); // b.eq
        b.fixup(4, l, FixupKind::Imm19);
        b.put_u32(0xd503_201f);
        b.bind(l);
        b.resolve(0).unwrap();
        assert_eq!(b.read_u32(0), 0x1400_0003);
        assert_eq!(b.read_u32(4), 0x5400_0000 | (2 << 5));
    }

    #[test]
    fn arm64_conditional_branches_reach_one_mebibyte() {
        let mut b = CodeBuf::new();
        let l = b.label();

        b.put_u32(0x5400_0000);
        b.fixup(0, l, FixupKind::Imm19);
        b.put(&vec![0; (1 << 20) - 4]);
        b.bind(l);
        assert_eq!(
            b.resolve(0),
            Err(AsmError::OutOfRange {
                at: 0,
                label: l
            })
        );
    }

    #[test]
    fn resolve_leaves_the_fixups_of_older_labels() {
        let mut b = CodeBuf::new();
        let outer = b.label();
        let mark = b.mark();
        let inner = b.label();

        b.fixup(0, outer, FixupKind::Rel32);
        b.put_u32(0);
        b.fixup(4, inner, FixupKind::Rel32);
        b.put_u32(0);
        b.bind(inner);
        b.resolve(mark).unwrap();
        b.bind(outer);
        b.resolve(0).unwrap();
        assert_eq!(b.read_u32(0), 4);
        assert_eq!(b.read_u32(4), 0);
    }

    #[test]
    fn patch_and_clear_keep_working() {
        let mut b = CodeBuf::new();

        b.put_u32(0);
        b.patch_u32(0, 0xdead_beef);
        assert_eq!(b.read_u32(0), 0xdead_beef);
        b.clear();
        assert_eq!(b.pos(), 0);
        assert_eq!(b.mark(), 0);
    }
}
