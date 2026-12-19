//! What a relocation is: the field it patches, how the sink's kinds map to Mach-O's, and the
//! 24-byte record the writer spools for each.
#![allow(
    clippy::disallowed_methods,
    reason = "a Mach-O object for x86-64 and arm64 is little-endian, so its fields are written as such"
)]
use crate::{Machine, RelocKind};

pub(super) const SECTION_TARGET: u32 = 1 << 31;

/// What a field holds, in the terms the relocation types need.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fix {
    Abs64,
    Abs32,
    X64Signed,
    X64Branch,
    X64Got,
    /// A signed field followed by 1, 2 or 4 bytes of immediate in its instruction.
    X64Signed1,
    X64Signed2,
    X64Signed4,
    A64Branch,
    A64Page,
    A64PageOff,
    A64GotPage,
    A64GotPageOff,
}

pub(super) const FIXES: [Fix; 13] = [
    Fix::Abs64,
    Fix::Abs32,
    Fix::X64Signed,
    Fix::X64Branch,
    Fix::X64Got,
    Fix::X64Signed1,
    Fix::X64Signed2,
    Fix::X64Signed4,
    Fix::A64Branch,
    Fix::A64Page,
    Fix::A64PageOff,
    Fix::A64GotPage,
    Fix::A64GotPageOff,
];

impl Fix {
    /// The relocation type, whether it is pc-relative and the log2 of its length.
    pub(super) fn info(self) -> (u32, bool, u32) {
        match self {
            Fix::Abs64 => (0, false, 3),
            Fix::Abs32 => (0, false, 2),
            Fix::X64Signed => (1, true, 2),
            Fix::X64Branch => (2, true, 2),
            Fix::X64Got => (3, true, 2),
            Fix::X64Signed1 => (6, true, 2),
            Fix::X64Signed2 => (7, true, 2),
            Fix::X64Signed4 => (8, true, 2),
            Fix::A64Branch => (2, true, 2),
            Fix::A64Page => (3, true, 2),
            Fix::A64PageOff => (4, false, 2),
            Fix::A64GotPage => (5, true, 2),
            Fix::A64GotPageOff => (6, false, 2),
        }
    }

    pub(super) fn width(self) -> u64 {
        1 << self.info().2
    }

    pub(super) fn x64_pcrel(self) -> bool {
        matches!(
            self,
            Fix::X64Signed
                | Fix::X64Branch
                | Fix::X64Got
                | Fix::X64Signed1
                | Fix::X64Signed2
                | Fix::X64Signed4
        )
    }

    /// An arm64 instruction field, whose addend travels as its own entry.
    pub(super) fn a64_instruction(self) -> bool {
        matches!(
            self,
            Fix::A64Branch | Fix::A64Page | Fix::A64PageOff | Fix::A64GotPage | Fix::A64GotPageOff
        )
    }
}

/// The fix for `kind`, or `None` when the machine has no such relocation (or, for a section
/// target, no form without a symbol).
pub(super) fn fix_for(
    machine: Machine,
    kind: RelocKind,
    section_target: bool,
    addend: i64,
) -> Option<Fix> {
    let fix = match (machine, kind) {
        (_, RelocKind::Abs64) => Fix::Abs64,
        (_, RelocKind::Abs32) => Fix::Abs32,
        // A field that ends before its instruction does (`cmp [rip+x], imm`) has the addend
        // -4 less the immediate's size. The field holds the same `A + 4`; the type tells the
        // linker that the immediate follows.
        (Machine::X64, RelocKind::X64Pc32) if !section_target && addend == -5 => Fix::X64Signed1,
        (Machine::X64, RelocKind::X64Pc32) if !section_target && addend == -6 => Fix::X64Signed2,
        (Machine::X64, RelocKind::X64Pc32) if !section_target && addend == -8 => Fix::X64Signed4,
        (Machine::X64, RelocKind::Rel32 | RelocKind::X64Pc32) => Fix::X64Signed,
        (Machine::X64, RelocKind::X64Plt32) => Fix::X64Branch,
        (Machine::X64, RelocKind::X64GotPcRel) => Fix::X64Got,
        (Machine::A64, RelocKind::A64Call26 | RelocKind::A64Jump26) => Fix::A64Branch,
        (Machine::A64, RelocKind::A64Page21) => Fix::A64Page,
        (
            Machine::A64,
            RelocKind::A64PageOff12 {
                scale: 1 | 2 | 4 | 8 | 16,
            },
        ) => Fix::A64PageOff,
        (Machine::A64, RelocKind::A64GotPage21) => Fix::A64GotPage,
        (Machine::A64, RelocKind::A64GotPageOff12) => Fix::A64GotPageOff,
        _ => return None,
    };

    // Only an absolute address or an x86-64 signed field can be section-relative here.
    let by_section = matches!(
        fix,
        Fix::Abs64 | Fix::Abs32 | Fix::X64Signed | Fix::X64Branch
    );

    (!section_target || by_section).then_some(fix)
}

/// One relocation as spooled: 24 bytes. `ty` is the fix, with the top bit set when `target` is
/// a section.
#[derive(Clone, Copy)]
pub(super) struct Rec {
    pub(super) off: u64,
    pub(super) addend: i64,
    pub(super) target: u32,
    pub(super) ty: u32,
}

impl Rec {
    pub(super) fn bytes(self) -> [u8; 24] {
        let mut b = [0; 24];

        b[..8].copy_from_slice(&self.off.to_le_bytes());
        b[8..16].copy_from_slice(&self.addend.to_le_bytes());
        b[16..20].copy_from_slice(&self.target.to_le_bytes());
        b[20..].copy_from_slice(&self.ty.to_le_bytes());
        b
    }

    pub(super) fn from_bytes(b: &[u8; 24]) -> Self {
        let u8s = |at: usize| <[u8; 8]>::try_from(&b[at..at + 8]).expect("8 bytes");
        let u4s = |at: usize| <[u8; 4]>::try_from(&b[at..at + 4]).expect("4 bytes");

        Self {
            off: u64::from_le_bytes(u8s(0)),
            addend: i64::from_le_bytes(u8s(8)),
            target: u32::from_le_bytes(u4s(16)),
            ty: u32::from_le_bytes(u4s(20)),
        }
    }

    pub(super) fn fix(self) -> Fix {
        FIXES[(self.ty & !SECTION_TARGET) as usize]
    }

    pub(super) fn is_section(self) -> bool {
        self.ty & SECTION_TARGET != 0
    }
}

/// What the writer does with one relocation.
pub(super) enum Disp {
    /// The field is patched with `value` (the distance to the target) and no entry is written.
    Resolved {
        value: i64,
    },
    /// An entry is written; `content` is what the field holds (zero: nothing to store).
    Entry {
        by: By,
        content: i64,
        /// An arm64 addend that needs an `ARM64_RELOC_ADDEND` entry first.
        addend: i64,
    },
}

/// What an entry names.
#[derive(Clone, Copy)]
pub(super) enum By {
    Sym(u32),
    Section(u32),
}
