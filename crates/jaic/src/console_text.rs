//! UTF-8 text that reaches a Windows console in pieces, as the UTF-16 the console takes.
//!
//! A character cut between two pieces is held back until the next piece completes it, and each
//! maximal invalid part becomes one U+FFFD, as the Unicode standard recommends. The standard
//! library's own console writer fails on invalid bytes and then drops the rest of the piece.

/// The UTF-16 units of `bytes` after the `carry` of the piece before it. What ends inside a
/// character stays in `carry` for the next piece.
pub(crate) fn utf16(carry: &mut Vec<u8>, bytes: &[u8]) -> Vec<u16> {
    carry.extend_from_slice(bytes);
    let mut units: Vec<u16> = Vec::with_capacity(carry.len());
    let mut rest: &[u8] = carry;

    loop {
        match std::str::from_utf8(rest) {
            Ok(text) => {
                units.extend(text.encode_utf16());
                rest = &[];

                break;
            }
            Err(error) => {
                let (good, bad) = rest.split_at(error.valid_up_to());

                units.extend(String::from_utf8_lossy(good).encode_utf16());

                match error.error_len() {
                    None => {
                        rest = bad;
                        break;
                    }
                    Some(len) => {
                        units.push(0xFFFD);
                        rest = &bad[len..];
                    }
                }
            }
        }
    }

    let kept = rest.to_vec();

    *carry = kept;
    units
}

#[cfg(test)]
mod tests {
    use super::utf16;

    /// The pieces of `stdlib/Basic/tests/console-windows.jai`, each of which is one write.
    const PIECES: [&[u8]; 8] = [
        b"\xe2\x94\x8c\xe2\x94\x80 ok",
        b"\xe2\x94",
        b"\x80",
        b"a\xffb",
        b"\xe2\x94",
        b"z",
        b"\xc3\xa9",
        b" \xe2\x94\x80 \xc3\xa9 \xe2\x9c\x93",
    ];

    #[test]
    fn pieces_that_cut_and_break_characters_come_out_as_one_text() {
        let mut carry = Vec::new();
        let units: Vec<u16> = PIECES
            .iter()
            .flat_map(|piece| utf16(&mut carry, piece))
            .collect();

        assert_eq!(
            String::from_utf16_lossy(&units),
            "\u{250c}\u{2500} ok\u{2500}a\u{fffd}b\u{fffd}z\u{e9} \u{2500} \u{e9} \u{2713}"
        );
        assert!(carry.is_empty());
    }

    #[test]
    fn a_character_cut_at_the_end_waits_for_the_next_piece() {
        let mut carry = Vec::new();

        assert_eq!(utf16(&mut carry, b"\xf0\x9f"), Vec::<u16>::new());
        assert_eq!(carry, b"\xf0\x9f");
        assert_eq!(utf16(&mut carry, b"\x98\x80"), vec![0xd83d, 0xde00]);
        assert!(carry.is_empty());
    }

    #[test]
    fn each_maximal_invalid_part_is_one_replacement() {
        let mut carry = Vec::new();

        assert_eq!(
            utf16(&mut carry, b"\xff\xfe\xe2\x94a"),
            vec![0xfffd, 0xfffd, 0xfffd, 0x61]
        );
    }
}
