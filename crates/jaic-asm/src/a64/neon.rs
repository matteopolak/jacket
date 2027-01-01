//! How the Advanced SIMD operands are written.
use super::Neon;

/// The arrangement of 16 bytes in lanes of `lane` bytes.
pub(super) fn arrangement(lane: u8) -> &'static str {
    ["16b", "8h", "4s", "2d"][lane.trailing_zeros() as usize]
}

/// The name of one lane of `lane` bytes.
pub(super) fn element(lane: u8) -> &'static str {
    ["b", "h", "s", "d"][lane.trailing_zeros() as usize]
}

/// The arrangement `op`'s operands are written with for lanes of `lane` bytes.
pub(super) fn operands(op: Neon, lane: u8) -> &'static str {
    if op.is_bitwise() {
        "16b"
    } else {
        arrangement(lane)
    }
}
