//! The arm64 `b` and `bl` offset, which the writers fill in themselves when a branch stays in its
//! section: 26 bits that count instructions from the branch.

#![allow(
    clippy::disallowed_methods,
    reason = "arm64 instructions are little-endian"
)]

/// The field for a branch of `value` bytes, or `None` when `value` is not a multiple of four or
/// is out of reach (128 MiB either way).
pub(crate) fn imm26(value: i64) -> Option<u32> {
    let reaches = value % 4 == 0 && (-(1 << 27)..1 << 27).contains(&value);

    reaches.then_some((value >> 2) as u32 & 0x03ff_ffff)
}

/// Puts `imm` into the branch instruction in `word` (four bytes), keeping its opcode.
pub(crate) fn set_imm26(word: &mut [u8], imm: u32) {
    let old = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);

    word.copy_from_slice(&((old & 0xfc00_0000) | imm).to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_is_checked_for_reach_and_alignment() {
        assert_eq!(imm26(0), Some(0));
        assert_eq!(imm26(8), Some(2));
        assert_eq!(imm26(-4), Some(0x03ff_ffff));
        assert_eq!(imm26((1 << 27) - 4), Some(0x01ff_ffff));
        assert_eq!(imm26(-(1 << 27)), Some(0x0200_0000));

        for value in [2, -2, 1 << 27, -(1 << 27) - 4] {
            assert_eq!(imm26(value), None, "{value}");
        }
    }

    #[test]
    fn the_opcode_is_kept() {
        // `bl .`, then the same with an offset of -4.
        let mut word = 0x9400_0000u32.to_le_bytes();

        set_imm26(&mut word, 0x03ff_ffff);

        assert_eq!(u32::from_le_bytes(word), 0x97ff_ffff);
    }
}
