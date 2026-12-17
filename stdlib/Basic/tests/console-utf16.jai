// The UTF-8 to UTF-16 conversion behind console output on Windows (internal/runtime/utf16-stream),
// tested on every host.
#import "Basic";
#import "Extensions/Testing";
Stream :: #import "internal/runtime/utf16-stream";

// Feeds each piece of `pieces` to one decoder and returns all the UTF-16 it gave.
convert :: (pieces: ..string) -> [..] u16 {
    decoder: Stream.Utf8_To_Utf16;
    out: [..] u16;
    out.allocator = temp;

    for piece: pieces {
        wide: [16] u16;
        done := 0;

        while done < piece.count {
            consumed, units := Stream.utf8_to_utf16(*decoder, piece.data + done, piece.count - done, wide.data, wide.count);

            assert(consumed > 0, "a call with room makes progress");
            for 0..units - 1 array_add(*out, wide[it]);
            done += consumed;
        }
    }

    return out;
}

expect_units :: (got: [..] u16, want: ..u16, loc := #caller_location) {
    expect_equal(got.count, want.count, "unit count", loc = loc);
    if got.count != want.count return;

    for want expect_equal(got[it_index], it, "unit", loc = loc);
}

// Every length of character converts, a supplementary one to a surrogate pair.
whole_characters_convert :: () {
    expect_units(convert("a\xc3\xa9\xe2\x94\x80\xf0\x9f\x98\x80"), 0x61, 0xe9, 0x2500, 0xd83d, 0xde00);
} @test

// A character cut between two writes comes out whole when its last byte arrives.
a_character_split_across_writes_is_held_back :: () {
    expect_units(convert("\xe2", "\x94\x80"), 0x2500);
    expect_units(convert("\xe2\x94", "\x80x"), 0x2500, 0x78);
    expect_units(convert("\xf0", "\x9f", "\x98", "\x80"), 0xd83d, 0xde00);
} @test

// The held-back bytes give nothing until the character is complete.
held_back_bytes_give_no_units :: () {
    decoder: Stream.Utf8_To_Utf16;
    wide: [4] u16;
    text := "\xe2\x94";

    consumed, units := Stream.utf8_to_utf16(*decoder, text.data, text.count, wide.data, wide.count);

    expect_equal(consumed, 2);
    expect_equal(units, 0);
} @test

// Each maximal invalid part is one U+FFFD; the byte that ends it is read again.
invalid_bytes_become_replacement_characters :: () {
    expect_units(convert("\x80"), 0xfffd);
    expect_units(convert("\xc0\xaf"), 0xfffd, 0xfffd);
    expect_units(convert("\xe2\x94A"), 0xfffd, 0x41);
    expect_units(convert("\xed\xa0\x80"), 0xfffd, 0xfffd, 0xfffd);
    expect_units(convert("\xf4\x90\x80\x80"), 0xfffd, 0xfffd, 0xfffd, 0xfffd);
    expect_units(convert("\xf5"), 0xfffd);
    expect_units(convert("\xe2\xe2\x94\x80"), 0xfffd, 0x2500);
} @test

// A held-back sequence that the next write does not continue is one U+FFFD.
a_broken_held_back_sequence_becomes_one_replacement :: () {
    expect_units(convert("\xe2\x94", "A"), 0xfffd, 0x41);
    expect_units(convert("\xf0\x9f", "\xf0\x9f\x98\x80"), 0xfffd, 0xd83d, 0xde00);
} @test

// With little room the call stops at a character boundary; the rest converts on the next call.
a_full_buffer_stops_between_characters :: () {
    decoder: Stream.Utf8_To_Utf16;
    wide: [3] u16;
    text := "ab\xf0\x9f\x98\x80c";

    consumed, units := Stream.utf8_to_utf16(*decoder, text.data, text.count, wide.data, wide.count);

    expect_equal(consumed, 2);
    expect_equal(units, 2);

    consumed, units = Stream.utf8_to_utf16(*decoder, text.data + 2, text.count - 2, wide.data, wide.count);

    expect_equal(consumed, 5);
    expect_equal(units, 3);
    expect_equal(wide[0], 0xd83d);
    expect_equal(wide[1], 0xde00);
    expect_equal(wide[2], 0x63);
} @test
// Ours: console platform glue
