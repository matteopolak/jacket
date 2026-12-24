//! The widths a short copy moves its bytes in.
//!
//! A processor forwards a store to a later load that reads no more than the store wrote. A struct
//! is often copied right after its fields were written, so a move that reads across two of them
//! (8 bytes over two `float32`s, or two moves that overlap) waits until both reach the cache.
//! `Inst::Copy` has no field types, only a size, which bounds them: a size of `4n + 2` has no
//! field wider than 2 bytes, other sizes under 16 that are no multiple of 8 have none wider than 4.

/// The `(offset, width)` moves of the bytes `from..size` of a copy of `size` bytes, fewer than
/// 16 of them left: widths of 8, 4, 2 and 1, none overlapping.
pub(crate) fn copy_parts(from: u64, size: u64) -> impl Iterator<Item = (u64, u32)> {
    let widest: u64 = match size - from {
        8 => 8,
        _ if size < 16 && size % 4 == 2 => 2,
        _ => 4,
    };
    let mut at = from;

    std::iter::from_fn(move || {
        let left = size - at;

        if left == 0 {
            return None;
        }

        let mut width = widest;

        while width > left {
            width /= 2;
        }

        let part = (at, width as u32);

        at += width;
        Some(part)
    })
}

#[cfg(test)]
mod tests {
    use super::copy_parts;

    fn widths(from: u64, size: u64) -> Vec<u32> {
        copy_parts(from, size).map(|(_, width)| width).collect()
    }

    #[test]
    fn parts_cover_the_bytes_once() {
        for size in 1..64 {
            let from = size & !15;
            let mut at = from;

            for (start, width) in copy_parts(from, size) {
                assert_eq!(start, at, "{size}");
                at += u64::from(width);
            }

            assert_eq!(at, size);
        }
    }

    #[test]
    fn a_part_is_no_wider_than_a_field_of_its_size() {
        assert_eq!(widths(0, 12), [4, 4, 4]);
        assert_eq!(widths(0, 6), [2, 2, 2]);
        assert_eq!(widths(0, 10), [2, 2, 2, 2, 2]);
        assert_eq!(widths(0, 7), [4, 2, 1]);
        assert_eq!(widths(0, 15), [4, 4, 4, 2, 1]);
        assert_eq!(widths(0, 8), [8]);
        assert_eq!(widths(16, 28), [4, 4, 4]);
        assert_eq!(widths(16, 24), [8]);
    }
}
