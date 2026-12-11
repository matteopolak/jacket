// Stepping backward over text that is not valid UTF-8 agrees with decoding it forward.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Text_Buffer";

previous_code_point_agrees_with_decoding_malformed_text :: () {
    // A stray byte is a code point of its own going forward, so it must be going backward.
    texts := string.["a\x80", "\x80\x80", "a\x80\x80\x80\x80\x80", "\xc3\xa9\x80", "\xe2\x82\xac\xac", "\xe2\x82", "\xf0\x9f\x98", "a\xc3", "\xc3\xc3\xa9", "\xff\xa9", "\xc0\x80"];

    for text: texts {
        starts: [..] int;
        starts.allocator = temp;
        at := 0;

        while at < text.count {
            array_add(*starts, at);
            _, size := decode_at(text, at);
            at += size;
        }

        at = text.count;

        for #v2 < starts {
            at = previous_code_point(text, at);
            expect(at == it, tprint("text % stepped back to % but the character starts at %", it_index, at, it));
        }
    }
} @test

previous_word_stops_before_a_stray_byte :: () {
    expect_equal(previous_word("ab \x80", 4), 3);
    expect_equal(next_word("ab \x80", 2), 4);
} @test
