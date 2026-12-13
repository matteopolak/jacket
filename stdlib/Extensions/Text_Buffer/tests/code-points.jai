// Code point decoding, backward steps over malformed text, word classes and piece-spanning reads.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Text_Buffer";

decode_at_reads_every_length :: () {
    code, size := decode_at("a", 0);

    expect(code == #char "a" && size == 1, "ascii");
    code, size = decode_at("\xc3\xa9", 0);
    expect(code == 0xe9 && size == 2, "two bytes");
    code, size = decode_at("\xe2\x82\xac", 0);
    expect(code == 0x20ac && size == 3, "three bytes");
    code, size = decode_at("x\xf0\x9f\x98\x80", 1);
    expect(code == 0x1f600 && size == 4, "four bytes at an offset");
} @test

decode_at_never_stalls :: () {
    bad := string.["\xff", "\x80", "\xc3", "\xe2\x82", "\xf0\x9f\x98", "\xc0\x80", "\xed\xa0\x80", "\xf4\x90\x80\x80"];

    for text: bad {
        code, size := decode_at(text, 0);
        expect(code == 0xfffd && size >= 1, tprint("malformed text %", it_index));
    }

    code, size := decode_at("abc", 3);

    expect(code == 0xfffd && size == 0, "index at the end");
    code, size = decode_at("abc", -1);
    expect(code == 0xfffd && size == 0, "negative index");
    code, size = decode_at("", 0);
    expect(code == 0xfffd && size == 0, "empty text");
} @test

previous_code_point_steps_back_over_valid_text :: () {
    text := "a\xc3\xa9\xe2\x82\xac\xf0\x9f\x98\x80z";

    // Starts: a 0, e-acute 1, euro 3, emoji 6, z 10, end 11.
    expect_equal(previous_code_point(text, 11), 10);
    expect_equal(previous_code_point(text, 10), 6);
    expect_equal(previous_code_point(text, 6), 3);
    expect_equal(previous_code_point(text, 3), 1);
    expect_equal(previous_code_point(text, 1), 0);
    expect_equal(previous_code_point(text, 0), 0);
    expect_equal(previous_code_point(text, 99), 10);
    expect_equal(previous_code_point(text, -5), 0);
    expect_equal(previous_code_point("", 0), 0);
} @test

previous_code_point_walks_back_to_every_forward_start :: () {
    text := "ab\xc3\xa9\xe2\x82\xac\xf0\x9f\x98\x80 \xf0\x9f\x8e\x89!";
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
        expect_equal(at, it);
    }
} @test

word_classes :: () {
    expect(word_class(#char " ") == .SPACE && word_class(#char "\t") == .SPACE, "blanks");
    expect(word_class(0xa0) == .SPACE && word_class(0x3000) == .SPACE, "no-break and ideographic spaces");
    expect(word_class(#char "a") == .WORD && word_class(#char "Z") == .WORD && word_class(#char "5") == .WORD && word_class(#char "_") == .WORD, "ascii word characters");
    expect(word_class(#char "-") == .PUNCTUATION && word_class(#char ".") == .PUNCTUATION && word_class(#char "/") == .PUNCTUATION, "ascii punctuation");
    expect(word_class(#char "@") == .PUNCTUATION && word_class(#char "[") == .PUNCTUATION && word_class(#char "`") == .PUNCTUATION && word_class(#char "{") == .PUNCTUATION, "characters next to the letter ranges");
    expect(word_class(0xe9) == .WORD && word_class(0x4e2d) == .WORD && word_class(0x1f600) == .WORD, "letters and emoji outside ASCII");
    expect(word_class(0x2014) == .PUNCTUATION && word_class(0xbf) == .PUNCTUATION && word_class(0xd7) == .PUNCTUATION, "general punctuation");
    expect(word_class(0x3001) == .PUNCTUATION && word_class(0xff01) == .PUNCTUATION && word_class(0x2192) == .PUNCTUATION, "ideographic, fullwidth and arrows");
    expect(word_class(0) == .PUNCTUATION && word_class(0x7f) == .PUNCTUATION, "control characters");
} @test

words_split_by_class :: () {
    expect_equal(next_word("foo_bar baz", 0), 7);
    expect_equal(next_word("foo.bar", 0), 3);
    expect_equal(next_word("foo.bar", 3), 4);
    expect_equal(next_word("  ", 0), 2);
    expect_equal(next_word("", 0), 0);
    expect_equal(next_word("abc", 99), 3);
    expect_equal(next_word("abc", -4), 3);
    expect_equal(previous_word("foo.bar", 7), 4);
    expect_equal(previous_word("foo.bar", 4), 3);
    expect_equal(previous_word("  ", 2), 0);
    expect_equal(previous_word("abc", 0), 0);
    expect_equal(previous_word("abc", 99), 0);
    expect_equal(next_word("caf\xc3\xa9 au", 0), 5);
    expect_equal(previous_word("caf\xc3\xa9 au", 5), 0);
} @test

byte_at_reads_across_pieces :: () {
    buffer: Text_Buffer;

    defer free_buffer(*buffer);
    set_text(*buffer, "0123456789");
    insert(*buffer, 5, "abc");
    erase(*buffer, 0, 2);
    insert(*buffer, 0, "XY");
    expected := "XY234abc56789";

    expect_equal(buffer.length, expected.count);

    for expected {
        expect(byte_at(*buffer, it_index) == it, tprint("offset %", it_index));
    }

    expect(byte_at(*buffer, -1) == 0, "before the start");
    expect(byte_at(*buffer, expected.count) == 0, "at the end");
    expect(byte_at(*buffer, 1000) == 0, "past the end");

    empty: Text_Buffer;

    defer free_buffer(*empty);
    expect(byte_at(*empty, 0) == 0, "empty buffer");
} @test

free_history_releases_and_resets :: () {
    buffer: Text_Buffer;

    defer free_buffer(*buffer);
    set_text(*buffer, "abc");
    insert(*buffer, 3, "d");
    seal_undo(*buffer);
    insert(*buffer, 0, "x");
    undo(*buffer);
    expect(can_undo(*buffer) && can_redo(*buffer), "both stacks have entries");

    free_history(*buffer.history);
    expect(!can_undo(*buffer) && !can_redo(*buffer), "free_history empties both stacks");
    expect_equal(buffer.history.open_depth, 0);

    // The buffer keeps working, and records history again.
    insert(*buffer, 0, "y");
    expect(can_undo(*buffer), "records again");
    undo(*buffer);
    expect_equal(buffer_to_string(*buffer, temp), "abcd");

    free_history(*buffer.history);
    free_history(*buffer.history);
} @test
