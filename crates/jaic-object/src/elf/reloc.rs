//! ELF relocation types, the fields the writer resolves itself.
#![allow(
    clippy::disallowed_methods,
    reason = "an ELF object for x86-64 and arm64 is little-endian, so its fields are written as such"
)]

use crate::{Machine, RelocKind};

/// The ELF relocation type for `kind`, or `None` when the machine has none.
pub(super) fn reloc_type(machine: Machine, kind: RelocKind) -> Option<u32> {
    match machine {
        Machine::X64 => Some(match kind {
            RelocKind::Abs64 => 1,
            RelocKind::Rel32 | RelocKind::X64Pc32 => 2,
            RelocKind::X64Plt32 => 4,
            RelocKind::X64GotPcRel => 9,
            RelocKind::Abs32 => 10,
            _ => return None,
        }),
        Machine::A64 => Some(match kind {
            RelocKind::Abs64 => 257,
            RelocKind::Abs32 => 258,
            RelocKind::Rel32 => 261,
            RelocKind::A64Page21 => 275,
            RelocKind::A64PageOff12 {
                scale: 1,
            } => 277,
            RelocKind::A64PageOff12 {
                scale: 2,
            } => 284,
            RelocKind::A64PageOff12 {
                scale: 4,
            } => 285,
            RelocKind::A64PageOff12 {
                scale: 8,
            } => 286,
            RelocKind::A64PageOff12 {
                scale: 16,
            } => 299,
            RelocKind::A64Jump26 => 282,
            RelocKind::A64Call26 => 283,
            RelocKind::A64GotPage21 => 311,
            RelocKind::A64GotPageOff12 => 312,
            _ => return None,
        }),
        _ => None,
    }
}

/// Whether `ty` is a relocation the writer can resolve itself, and how wide its field is.
pub(super) fn pcrel_field(machine: Machine, ty: u32) -> Option<Field> {
    match (machine, ty) {
        (Machine::X64, 2 | 4) | (Machine::A64, 261) => Some(Field::Word),
        (Machine::A64, 282 | 283) => Some(Field::Branch26),
        _ => None,
    }
}

/// The field of a reference of `kind` that the writer resolves itself, if it does.
pub(crate) fn in_place_field(machine: Machine, kind: RelocKind) -> Option<Field> {
    pcrel_field(machine, reloc_type(machine, kind)?)
}

/// Stores `value` in `field` (four bytes); `false` when it does not fit, leaving them as they are.
pub(crate) fn patch_field(field: Field, word: &mut [u8], value: i64) -> bool {
    match field {
        Field::Word => {
            let Ok(v) = i32::try_from(value) else {
                return false;
            };

            word.copy_from_slice(&v.to_le_bytes());
        }
        Field::Branch26 => {
            if value % 4 != 0 || !(-(1 << 27)..1 << 27).contains(&value) {
                return false;
            }

            let old = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
            let new = (old & 0xfc00_0000) | ((value >> 2) as u32 & 0x03ff_ffff);

            word.copy_from_slice(&new.to_le_bytes());
        }
    }

    true
}

#[derive(Clone, Copy)]
pub(crate) enum Field {
    /// A 32-bit field that holds the value.
    Word,
    /// The 26-bit word offset of `b` and `bl`.
    Branch26,
}
