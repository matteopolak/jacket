// UTF-8 to UTF-16 conversion for text that arrives in pieces, as a program's writes to a Windows
// console do. A character cut between two pieces is held in the decoder and finished by the next
// one. Each maximal invalid part becomes one U+FFFD, the way the Unicode standard recommends.

// The decoder's state between calls: the code point so far, the continuation bytes it still
// needs, and the range the next one must fall in. A zero value starts between characters.
Utf8_To_Utf16 :: struct {
    code: u32;
    needed: u8;
    lower: u8 = 0x80;
    upper: u8 = 0xbf;
}

// Converts UTF-8 from `bytes` (`count` of them) into UTF-16 in `wide`, which has room for
// `capacity` units, continuing whatever `decoder` holds. Returns how many bytes it read and
// how many units it wrote. It reads every byte unless `wide` fills, and then stops between
// characters. Bytes of an unfinished character at the end are read but give no units yet.
//
// No public module exports this, so the example is not run; `Basic/tests/console-utf16.jai` tests the same cases.
//
// ```jai,ignore
// decoder: Utf8_To_Utf16;
// wide: [4] u16;
// first := "\xe2\x94";
// rest := "\x80";
//
// consumed, units := utf8_to_utf16(*decoder, first.data, first.count, wide.data, wide.count);
// assert(consumed == 2 && units == 0);
//
// consumed, units = utf8_to_utf16(*decoder, rest.data, rest.count, wide.data, wide.count);
// assert(consumed == 1 && units == 1 && wide[0] == 0x2500);
// ```
utf8_to_utf16 :: (decoder: *Utf8_To_Utf16, bytes: *u8, count: s64, wide: *u16, capacity: s64) -> consumed: s64, units: s64 #no_context {
    REPLACEMENT :: 0xfffd;

    consumed := 0;
    units := 0;

    while consumed < count {
        byte := bytes[consumed];

        // The most one byte can give: an ASCII byte between characters gives one unit; any
        // other gives at most two (a surrogate pair, or U+FFFD for a broken sequence and the
        // byte that broke it read again).
        room := 2;

        if decoder.needed == 0 && byte < 0x80 room = 1;
        if capacity - units < room break;

        consumed += 1;

        if decoder.needed == 0 {
            if byte < 0x80 {
                wide[units] = byte;
                units += 1;
            } else if byte >= 0xc2 && byte <= 0xdf {
                decoder.needed = 1;
                decoder.code = byte & 0x1f;
            } else if byte >= 0xe0 && byte <= 0xef {
                if byte == 0xe0 decoder.lower = 0xa0;
                if byte == 0xed decoder.upper = 0x9f;

                decoder.needed = 2;
                decoder.code = byte & 0x0f;
            } else if byte >= 0xf0 && byte <= 0xf4 {
                if byte == 0xf0 decoder.lower = 0x90;
                if byte == 0xf4 decoder.upper = 0x8f;

                decoder.needed = 3;
                decoder.code = byte & 0x07;
            } else {
                wide[units] = REPLACEMENT;
                units += 1;
            }

            continue;
        }

        if byte < decoder.lower || byte > decoder.upper {
            // The sequence so far is one invalid part; `byte` starts over.
            decoder.* = .{};
            wide[units] = REPLACEMENT;
            units += 1;
            consumed -= 1;

            continue;
        }

        decoder.lower = 0x80;
        decoder.upper = 0xbf;
        decoder.code = (decoder.code << 6) | (byte & 0x3f);
        decoder.needed -= 1;

        if decoder.needed > 0 continue;

        code := decoder.code;

        decoder.* = .{};

        if code < 0x10000 {
            wide[units] = cast(u16) code;
            units += 1;
        } else {
            code -= 0x10000;
            wide[units] = cast(u16) (0xd800 | (code >> 10));
            wide[units + 1] = cast(u16) (0xdc00 | (code & 0x3ff));
            units += 2;
        }
    }

    return consumed, units;
}
