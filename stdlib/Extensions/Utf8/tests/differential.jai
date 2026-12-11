// The fast validators against a character-by-character walk with `decode`, and the scalar and
// ASCII predicates at their boundaries.
#import "Basic";
#import "Extensions/Testing";
U8 :: #import "Extensions/Utf8";

// Valid when `decode` accepts the characters one after another to the end.
valid_by_decoding :: (bytes: [] u8) -> bool {
    text := string.{ bytes.count, bytes.data };
    at: s64;

    while at < text.count {
        _, size := U8.decode(text, at);
        if size == 0 return false;
        at += size;
    }

    return true;
}

check_same :: (bytes: [] u8) {
    expect(U8.is_valid(bytes) == valid_by_decoding(bytes), tprint("bytes % (count %)", bytes[0], bytes.count));
}

two_byte_sequences_agree :: () {
    for first: 0..255 {
        for second: 0..255 {
            bytes := u8.[cast(u8) first, cast(u8) second];
            check_same(bytes);
        }
    }
} @test

three_byte_sequences_agree :: () {
    firsts := u8.[0xc1, 0xc2, 0xdf, 0xe0, 0xe1, 0xec, 0xed, 0xee, 0xef, 0xf0, 0x7f];
    tails := u8.[0x00, 0x7f, 0x80, 0x8f, 0x90, 0x9f, 0xa0, 0xbf, 0xc0, 0xff];

    for first: firsts {
        for second: 0..255 {
            for third: tails {
                bytes := u8.[first, cast(u8) second, third];
                check_same(bytes);
            }
        }
    }
} @test

four_byte_sequences_agree :: () {
    firsts := u8.[0xef, 0xf0, 0xf1, 0xf3, 0xf4, 0xf5, 0xf8];
    tails := u8.[0x00, 0x7f, 0x80, 0xbf, 0xc0];

    for first: firsts {
        for second: 0..255 {
            for third: tails {
                for fourth: tails {
                    bytes := u8.[first, cast(u8) second, third, fourth];
                    check_same(bytes);
                }
            }
        }
    }
} @test

validity_does_not_depend_on_the_eight_byte_fast_path :: () {
    // Valid and invalid characters at every offset of a longer text, so the fast path sees them
    // at each alignment and each distance from the end.
    snippets := string.["\xc3\xa9", "\xe2\x82\xac", "\xf0\x9f\x98\x80", "\xc0\x80", "\xed\xa0\x80", "\xf4\x90\x80\x80", "\xe2\x82", "\x80"];

    for snippet: snippets {
        for lead: 0..17 {
            for trail: 0..17 {
                bytes: [..] u8;
                bytes.allocator = temp;

                for 1..lead array_add(*bytes, #char "a");
                for snippet array_add(*bytes, it);
                for 1..trail array_add(*bytes, #char "z");

                check_same(bytes);
            }
        }
    }
} @test

ascii_check_sees_every_position_and_length :: () {
    for length: 0..40 {
        plain: [..] u8;
        plain.allocator = temp;
        for 1..length array_add(*plain, #char "x");

        expect(U8.is_ascii(plain), tprint("all ASCII, length %", length));
        expect(U8.is_valid(plain), tprint("valid, length %", length));

        for position: 0..length - 1 {
            mixed: [..] u8;
            mixed.allocator = temp;
            for plain array_add(*mixed, it);

            mixed[position] = 0x80;
            expect(!U8.is_ascii(mixed), tprint("byte % of % is not ASCII", position, length));
            expect(!U8.is_valid(mixed), tprint("a stray continuation byte at % of %", position, length));
        }
    }
} @test

ascii_boundary_bytes :: () {
    expect(U8.is_ascii(u8.[0]), "NUL");
    expect(U8.is_ascii(u8.[0x7f]), "DEL");
    expect(!U8.is_ascii(u8.[0x80]), "first byte past ASCII");
    expect(!U8.is_ascii(u8.[0xff]), "last byte");
    empty: [] u8;

    expect(U8.is_ascii(empty), "empty");
    expect(U8.is_valid(empty), "empty is valid");
} @test

scalar_boundaries :: () {
    expect(U8.is_scalar(0), "zero");
    expect(U8.is_scalar(0xd7ff), "just before the surrogates");
    expect(!U8.is_scalar(0xd800), "first surrogate");
    expect(!U8.is_scalar(0xdbff), "last high surrogate");
    expect(!U8.is_scalar(0xdc00), "first low surrogate");
    expect(!U8.is_scalar(0xdfff), "last surrogate");
    expect(U8.is_scalar(0xe000), "just after the surrogates");
    expect(U8.is_scalar(0x10ffff), "last scalar");
    expect(!U8.is_scalar(0x110000), "first past the range");
    expect(!U8.is_scalar(0xffffffff), "largest u32");
} @test

decoding_agrees_with_the_scalar_predicate :: () {
    for code: 0..0x10ffff {
        // Step through the range, and visit every boundary exactly.
        if code > 0x2000 && code < 0xd7f0 && code % 97 != 0 continue;
        if code > 0xe010 && code < 0xfff0 && code % 97 != 0 continue;
        if code > 0x10010 && code < 0x10fff0 && code % 997 != 0 continue;

        buffer: [4] u8;
        size := U8.encode(cast(u32) code, buffer.data);
        decoded, read := U8.decode(string.{ size, buffer.data }, 0);

        if U8.is_scalar(cast(u32) code) {
            expect(decoded == cast(u32) code && read == size, tprint("scalar % round trip", code));
        } else {
            expect(read == 0, tprint("surrogate % must not decode", code));
        }
    }
} @test
