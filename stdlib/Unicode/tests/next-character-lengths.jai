#import "Extensions/Testing";

next_character_steps_over_one_to_four_bytes :: () {
    text := "aé€\U0001F600z";

    expect_equal(text.count, 11);

    position := text.data;
    steps := s64.[1, 2, 3, 4, 1];
    offset := 0;

    for steps {
        expect(position == text.data + offset);
        position = U.unicode_next_character(position);
        offset += it;
    }

    expect(position == text.data + text.count);
} @test

next_character_trusts_the_lead_byte_only :: () {
    // A stray continuation byte steps by one; a lead byte promises its full length even when cut short.
    bytes: [4] u8 = .[0x80, 0xE2, 0x82, 0x00];
    expect(U.unicode_next_character(bytes.data) == bytes.data + 1);
    expect(U.unicode_next_character(bytes.data + 1) == bytes.data + 4);
} @test

#scope_file

U :: #import "Unicode";
// Cites: [@davidcolson/photon, source/main.jai:1508]
