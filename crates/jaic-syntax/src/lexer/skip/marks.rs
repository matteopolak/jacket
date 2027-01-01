//! Where the bytes that matter to a scan are in a text: 64 bytes are looked at together.
//!
//! What a file declares is told apart from what its bodies hold by brackets, strings and comments.
//! Those bytes are a tenth of the text, and a loop over every byte is most of what a scan costs.

/// How many bytes one [`Block`] says something of: one for each bit of a mask.
const BLOCK: usize = 64;

/// The marks among 64 bytes, a bit for each byte.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Block {
    /// `{`, `}`, `"`, `\`, `/`, `#` and `@`: what ends a body, and what may hide that.
    body: u64,
    /// `(`, `)`, `[`, `]` and `;`: what else matters in a statement.
    statement: u64,
    newline: u64,
}

/// Which bytes to find.
#[derive(Clone, Copy, Debug)]
pub(super) enum Mark {
    /// `{`, `}`, `"`, `\`, `/`, `#` and `@`.
    Body,
    /// Those, `(`, `)`, `[`, `]` and `;`.
    Statement,
    Newline,
}

/// The marks of a text.
pub(super) struct Marks {
    blocks: Vec<Block>,
}

impl Marks {
    pub(super) fn of(text: &[u8]) -> Self {
        let (whole, rest) = text.as_chunks::<BLOCK>();
        let mut last = [0; BLOCK];

        last[..rest.len()].copy_from_slice(rest);

        let mut blocks = Vec::with_capacity(whole.len() + 1);

        platform::classify(whole, &mut blocks);
        platform::classify(&[last], &mut blocks);
        Self {
            blocks,
        }
    }

    /// The first mark of the kind `mark` at or after `from`.
    #[inline]
    pub(super) fn next(&self, mark: Mark, from: usize) -> Option<usize> {
        let of = |block: &Block| match mark {
            Mark::Body => block.body,
            Mark::Statement => block.body | block.statement,
            Mark::Newline => block.newline,
        };
        let mut at = from / BLOCK;
        let mut found = of(self.blocks.get(at)?) & u64::MAX << (from % BLOCK);

        while found == 0 {
            at += 1;
            found = of(self.blocks.get(at)?);
        }

        Some(at * BLOCK + found.trailing_zeros() as usize)
    }
}

/// The bits of a byte's class. Each stands for the bytes whose high and low halves are both in a
/// set, so that a class is what the entries of its halves in [`HIGH`] and [`LOW`] have in common.
const BODY: u8 = 0b0000_1111;
const STATEMENT: u8 = 0b0111_0000;
const NEWLINE: u8 = 0b1000_0000;

/// The classes that the high half of a byte allows.
const HIGH: [u8; 16] = [
    NEWLINE,
    0,
    0b0001_0010, // `"`, `#` and `/`, or `(` and `)`
    0b0100_0000, // `;`
    0b0000_1000, // `@`
    0b0010_0100, // `\`, or `[` and `]`
    0,
    0b0000_0001, // `{` and `}`
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
];

/// The classes that the low half of a byte allows.
const LOW: [u8; 16] = [
    0b0000_1000, // `@`
    0,
    0b0000_0010, // `"`
    0b0000_0010, // `#`
    0,
    0,
    0,
    0,
    0b0001_0000, // `(`
    0b0001_0000, // `)`
    NEWLINE,
    0b0110_0001, // `{`, `[` and `;`
    0b0000_0100, // `\`
    0b0010_0001, // `}` and `]`
    0,
    0b0000_0010, // `/`
];

/// The blocks of `text`, a byte at a time.
#[cfg(any(test, not(target_arch = "aarch64")))]
fn classify_bytes(text: &[[u8; BLOCK]], blocks: &mut Vec<Block>) {
    blocks.extend(text.iter().map(|bytes| {
        let mut block = Block::default();

        for (at, &b) in bytes.iter().enumerate() {
            let class = HIGH[usize::from(b >> 4)] & LOW[usize::from(b & 15)];

            block.body |= u64::from(class & BODY != 0) << at;
            block.statement |= u64::from(class & STATEMENT != 0) << at;
            block.newline |= u64::from(class & NEWLINE != 0) << at;
        }

        block
    }));
}

#[cfg(target_arch = "x86_64")]
mod platform {
    use std::arch::x86_64::{
        __m256i, _mm256_and_si256, _mm256_cmpgt_epi8, _mm256_movemask_epi8, _mm256_set_epi64x,
        _mm256_set1_epi8, _mm256_setzero_si256, _mm256_shuffle_epi8, _mm256_srli_epi16,
    };

    use super::{BLOCK, BODY, Block, HIGH, LOW, STATEMENT, classify_bytes};

    pub(super) fn classify(text: &[[u8; BLOCK]], blocks: &mut Vec<Block>) {
        if is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has the instructions the function is compiled to.
            #[allow(unsafe_code)]
            unsafe {
                classify_vectors(text, blocks);
            }
        } else {
            classify_bytes(text, blocks);
        }
    }

    #[target_feature(enable = "avx2")]
    fn vector(bytes: &[u8; 32]) -> __m256i {
        let (words, _) = bytes.as_chunks::<8>();

        _mm256_set_epi64x(
            i64::from_le_bytes(words[3]),
            i64::from_le_bytes(words[2]),
            i64::from_le_bytes(words[1]),
            i64::from_le_bytes(words[0]),
        )
    }

    #[target_feature(enable = "avx2")]
    fn classify_vectors(text: &[[u8; BLOCK]], blocks: &mut Vec<Block>) {
        // A lookup is made in each half of a vector.
        let twice = |table: [u8; 16]| {
            let mut both = [0; 32];

            both[..16].copy_from_slice(&table);
            both[16..].copy_from_slice(&table);
            both
        };
        let (high, low) = (vector(&twice(HIGH)), vector(&twice(LOW)));
        let half = _mm256_set1_epi8(15);
        let body = _mm256_set1_epi8(BODY.cast_signed());
        let statement = _mm256_set1_epi8(STATEMENT.cast_signed());
        let none = _mm256_setzero_si256();

        for bytes in text {
            let (parts, _) = bytes.as_chunks::<32>();
            let mut block = Block::default();

            // The second half first: what is found moves up as the next is put below it.
            for part in parts.iter().rev() {
                let bytes = vector(part);
                let above = _mm256_and_si256(_mm256_srli_epi16::<4>(bytes), half);
                let classes = _mm256_and_si256(
                    _mm256_shuffle_epi8(high, above),
                    _mm256_shuffle_epi8(low, _mm256_and_si256(bytes, half)),
                );
                let body = _mm256_cmpgt_epi8(_mm256_and_si256(classes, body), none);
                let statement = _mm256_cmpgt_epi8(_mm256_and_si256(classes, statement), none);

                block.body = block.body << 32 | mask(body);
                block.statement = block.statement << 32 | mask(statement);
                // The newline is the highest bit of its class, which is what a mask is made of.
                block.newline = block.newline << 32 | mask(classes);
            }

            blocks.push(block);
        }
    }

    #[target_feature(enable = "avx2")]
    fn mask(bytes: __m256i) -> u64 {
        u64::from(_mm256_movemask_epi8(bytes).cast_unsigned())
    }
}

#[cfg(target_arch = "aarch64")]
mod platform {
    use std::arch::aarch64::{
        uint8x16_t, vandq_u8, vcombine_u8, vcreate_u8, vdupq_n_u8, vgetq_lane_u64, vpaddq_u8,
        vqtbl1q_u8, vreinterpretq_u64_u8, vshrq_n_u8, vtstq_u8,
    };

    use super::{BLOCK, BODY, Block, HIGH, LOW, NEWLINE, STATEMENT};

    pub(super) fn classify(text: &[[u8; BLOCK]], blocks: &mut Vec<Block>) {
        // SAFETY: every processor of this architecture has the instructions.
        #[allow(unsafe_code)]
        unsafe {
            classify_vectors(text, blocks);
        }
    }

    #[target_feature(enable = "neon")]
    #[allow(
        clippy::disallowed_methods,
        reason = "bytes of the compiler's own memory, put in the lanes of a register in their order"
    )]
    fn vector(bytes: &[u8; 16]) -> uint8x16_t {
        let (words, _) = bytes.as_chunks::<8>();

        vcombine_u8(
            vcreate_u8(u64::from_le_bytes(words[0])),
            vcreate_u8(u64::from_le_bytes(words[1])),
        )
    }

    #[target_feature(enable = "neon")]
    fn classify_vectors(text: &[[u8; BLOCK]], blocks: &mut Vec<Block>) {
        let (high, low) = (vector(&HIGH), vector(&LOW));
        let half = vdupq_n_u8(15);
        // Each byte that is found keeps the bit of its place, and adding neighbours packs them.
        let places = vector(&[1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128]);

        for bytes in text {
            let (parts, _) = bytes.as_chunks::<16>();
            let mut classes = [half; 4];

            for (classes, part) in classes.iter_mut().zip(parts) {
                let bytes = vector(part);

                *classes = vandq_u8(
                    vqtbl1q_u8(high, vshrq_n_u8::<4>(bytes)),
                    vqtbl1q_u8(low, vandq_u8(bytes, half)),
                );
            }

            blocks.push(Block {
                body: mask(classes, vdupq_n_u8(BODY), places),
                statement: mask(classes, vdupq_n_u8(STATEMENT), places),
                newline: mask(classes, vdupq_n_u8(NEWLINE), places),
            });
        }
    }

    /// A bit for each byte of `classes` that has one of the bits of `of`.
    #[target_feature(enable = "neon")]
    fn mask([a, b, c, d]: [uint8x16_t; 4], of: uint8x16_t, places: uint8x16_t) -> u64 {
        let low = vpaddq_u8(
            vandq_u8(vtstq_u8(a, of), places),
            vandq_u8(vtstq_u8(b, of), places),
        );
        let high = vpaddq_u8(
            vandq_u8(vtstq_u8(c, of), places),
            vandq_u8(vtstq_u8(d, of), places),
        );
        let packed = vpaddq_u8(low, high);

        vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(packed, packed)))
    }
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
mod platform {
    pub(super) use super::classify_bytes as classify;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `b` is a mark of each kind.
    fn kinds(b: u8) -> [bool; 3] {
        let body = b"{}\"\\/#@".contains(&b);

        [body, body || b"()[];".contains(&b), b == b'\n']
    }

    #[test]
    fn a_byte_is_the_marks_it_is_wherever_it_stands() {
        for b in 0..=u8::MAX {
            for at in [0, 15, 16, 31, 32, 63, 64, 100, 129] {
                let mut text = vec![b' '; 130];

                text[at] = b;

                let marks = Marks::of(&text);

                for (mark, is) in [Mark::Body, Mark::Statement, Mark::Newline]
                    .into_iter()
                    .zip(kinds(b))
                {
                    assert_eq!(
                        marks.next(mark, 0),
                        is.then_some(at),
                        "{b} at {at}, {mark:?}"
                    );
                    assert_eq!(
                        marks.next(mark, at),
                        is.then_some(at),
                        "{b} at {at}, {mark:?}"
                    );
                    assert_eq!(marks.next(mark, at + 1), None, "{b} at {at}, {mark:?}");
                }
            }
        }
    }

    #[test]
    fn the_platform_finds_what_a_loop_over_the_bytes_does() {
        let text: Vec<[u8; BLOCK]> = (0..512)
            .map(|block| std::array::from_fn(|at| ((block * BLOCK + at) * 31 % 257) as u8))
            .collect();
        let (mut vectors, mut bytes) = (Vec::new(), Vec::new());

        platform::classify(&text, &mut vectors);
        classify_bytes(&text, &mut bytes);
        assert_eq!(vectors, bytes);
    }

    #[test]
    fn nothing_is_found_after_the_text() {
        for len in [0, 1, 64, 65] {
            let text = vec![b'{'; len];
            let marks = Marks::of(&text);

            assert_eq!(marks.next(Mark::Body, len), None);
            assert_eq!(marks.next(Mark::Body, len + 200), None);
        }
    }
}
