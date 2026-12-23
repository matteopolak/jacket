#import "Basic";
#import "Extensions/Unicode";
CT :: #import "Extensions/Testing";
Unicode :: #import "Unicode";

invalid_utf8_and_limits :: () {
    for text: string.["\x80", "\xC0\xAF", "\xED\xA0\x80", "\xF4\x90\x80\x80", "\xF0\x90", "ok\xFF"] {
        b: String_Builder;

        defer free_buffers(*b);
        append(*b, "prefix");
        error := normalize(text, .NFC, *b);

        assert(error.kind == .INVALID_UTF8);
        assert(builder_string_length(*b) == 6);
        _, error = is_normalized(text, .NFC);
        assert(error.kind == .INVALID_UTF8);

        for kind: 0..2 {
            iter := segments(text, cast(Segmentation) kind);

            while true {
                _, _, more := next_segment(*iter);
                if !more break;
            }

            assert(iter.error.kind == .INVALID_UTF8);
        }
    }

    b: String_Builder;

    defer free_buffers(*b);
    error := normalize("abc", .NFC, *b, .{ max_size = 2 });

    assert(error.kind == .LIMIT);
    error = normalize("ﬃ", .NFKD, *b, .{ max_output = 2 });
    assert(error.kind == .LIMIT && builder_string_length(*b) == 0);
    iter := segments("abc", .WORD, .{ max_size = 2 });

    assert(iter.error.kind == .LIMIT);
} @test

long_sequences_and_ownership :: () {
    source: String_Builder;

    defer free_buffers(*source);
    append(*source, "a");
    for 1..10000 append(*source, "́");

    append(*source, "̣");
    text := builder_to_string(*source);

    defer free(text);
    tally: CT.Tally;

    {
        push_allocator(CT.tally_proc, *tally);
        b: String_Builder;

        defer free_buffers(*b);
        error := normalize(text, .NFD, *b);

        assert(error.kind == .NONE);
        out := builder_to_string(*b);

        defer free(out);
        assert(out[1] == 0xCC && out[2] == 0xA3);
        error = normalize(text, .NFC, *b, .{ stream_safe = true });
        assert(error.kind == .NONE);
        safe := builder_to_string(*b);

        defer free(safe);
        assert(safe.count > text.count);
        again: String_Builder;

        defer free_buffers(*again);
        error = normalize(safe, .NFC, *again, .{ stream_safe = true });
        assert(error.kind == .NONE);
        same := builder_to_string(*again);

        defer free(same);
        assert(same == safe);
        yes, qc_error := is_normalized(out, .NFD);

        assert(yes && qc_error.kind == .NONE);
        iterator := segments(text, .GRAPHEME);
        start, end, more := next_segment(*iterator);

        assert(more && start == 0 && end == text.count);
    }

    assert(tally.outstanding == 0);
} @test

quick_check_maybe_and_reordering :: () {
    yes, error := is_normalized("Ḍ̇", .NFC);

    assert(!yes && error.kind == .NONE);
    b: String_Builder;

    defer free_buffers(*b);
    error = normalize("ạ́́", .NFD, *b);
    assert(error.kind == .NONE);
    text := builder_to_string(*b);

    defer free(text);
    assert(text == "ạ́́");
} @test

sinhala_composition_after_reordering :: () {
    b: String_Builder;

    defer free_buffers(*b);
    error := normalize("ෝ̴", .NFC, *b);

    assert(error.kind == .NONE);
    text := builder_to_string(*b);

    defer free(text);
    assert(text == "ෝ̴");
} @test

stream_safe_threshold_and_helper_limits :: () {
    b: String_Builder;

    defer free_buffers(*b);
    for 1..30 append(*b, "́");

    thirty := builder_to_string(*b);

    defer free(thirty);
    append(*b, thirty);
    append(*b, "̈́"); // Canonically expands to two nonstarters.
    source := builder_to_string(*b);

    defer free(source);
    error := normalize(source, .NFD, *b, .{ stream_safe = true });

    assert(error.kind == .NONE);
    safe := builder_to_string(*b);

    defer free(safe);
    assert(safe.count == 66);
    assert(safe[60] == 0xCD && safe[61] == 0x8F); // CGJ, then diaeresis and acute.
    _, error = next_grapheme("x", 0, .{ max_size = 0 });
    assert(error.kind == .LIMIT);
    _, error = previous_grapheme("x", 0, .{ max_size = 0 });
    assert(error.kind == .LIMIT);
    _, error = is_normalized("x", cast(Normalization_Form) 255);
    assert(error.kind == .INVALID_ARGUMENT);
} @test

allocation_balance_on_errors_and_maybe :: () {
    tally: CT.Tally;

    {
        push_allocator(CT.tally_proc, *tally);

        for input: string.["Ḍ̇", "a\xFF", "ﬃ", "각", "x"] {
            for f: 0..3 {
                b: String_Builder;

                defer free_buffers(*b);
                form := cast(Normalization_Form) f;

                normalize(input, form, *b);
                normalized := builder_to_string(*b);

                free(normalized);
                normalize(input, form, *b, .{ max_output = 1 });
                is_normalized(input, form);
            }
        }
    }

    assert(tally.outstanding == 0);
} @test

// A text is valid UTF-8 to the strict decoder when every character from the start decodes.
valid_for_the_strict_decoder :: (text: string) -> bool {
    at := 0;

    while at < text.count {
        _, size, status := Unicode.character_utf8_to_utf32(text.data + at, text.count - at, true);
        if status != .CONVERSION_OK return false;
        at += size;
    }

    return true;
}

// The quick paths for one-, two- and three-byte characters take what the full decoder takes and no more.
short_characters_are_accepted_as_the_full_decoder_accepts_them :: () {
    for lead: u8.[0x41, 0x7F, 0x80, 0xBF, 0xC0, 0xC1, 0xC2, 0xDF, 0xE0, 0xE1, 0xEC, 0xED, 0xEE, 0xEF, 0xF0] {
        for second: 0x7E..0xC1 {
            for third: u8.[0x41, 0x7F, 0x80, 0x9F, 0xA0, 0xBF, 0xC0] {
                bytes := u8.[lead, cast(u8) second, third];

                for length: 1..3 {
                    cut := string.{ length, bytes.data };
                    _, error := is_normalized(cut, .NFC);

                    assert((error.kind == .NONE) == valid_for_the_strict_decoder(cut), "% bytes % % %", length, lead, second, third);
                }
            }
        }
    }
} @test

// A value past the code space has no class of its own, so it reads as left to right, the class of an unassigned
// character outside the right-to-left blocks.
a_value_past_the_code_space_has_a_bidi_class :: () {
    for cp: u32.[0x110000, 0x7FFF_FFFF, 0xFFFF_FFFF] assert(bidi_class(cp) == .L);
} @test

// Every offset, also one inside a character, gives the start of the cluster that holds the byte before it.
previous_grapheme_takes_any_offset :: () {
    text := "a\xc3\xa9\xcc\x81\xe2\x82\xac\xf0\x9f\x87\xa6\xf0\x9f\x87\xa7!";
    starts := int.[0, 1, 5, 8, 16];

    for index: 0..text.count {
        expected := 0;

        for starts if it < index expected = it;

        start, error := previous_grapheme(text, index);

        assert(error.kind == .NONE && start == expected, "offset % gave %, %", index, start, error.kind);
    }
} @test

// Laying a document out asks for the runs of each of its lines, here each a paragraph.
bidi_runs_finds_the_paragraph_of_a_line :: () {
    b: String_Builder;

    defer free_buffers(*b);
    for 1..50000 append(*b, "a \xd7\x90\n");

    text := builder_to_string(*b);

    defer free(text);
    levels, error := bidi_levels(text, .AUTO);

    defer free(*levels);
    assert(error.kind == .NONE && levels.paragraphs.count == 50000);

    runs: [..] Bidi_Run;

    defer array_free(runs);

    for levels.paragraphs {
        runs.count = 0;
        assert(bidi_runs(levels, it.start, it.end, *runs).kind == .NONE);
        assert(runs.count == 3 && runs[0].start == it.start && runs[runs.count - 1].end == it.end);
    }
} @test
