#import "Basic";
#import "String";
#import "File";
#import "Unicode";
#import "Extensions/System";
#import "Extensions/Unicode";
#import "Extensions/Testing";

hex :: (s: string) -> u32 {
    n: u32;

    for s {
        digit := ifx it <= #char "9" then it - #char "0" else it - #char "A" + 10;
        n = n * 16 + digit;
    }

    return n;
}

encode :: (builder: *String_Builder, cp: u32) {
    buffer: [4] u8;
    encoded := string.{ 4, buffer.data };
    character_utf32_to_utf8(cp, *encoded);
    append(builder, encoded);
}

codepoints :: (field: string) -> string {
    b: String_Builder;
    tokens := split(trim(field), #char " ");

    defer free(tokens.data);
    for tokens if it.count encode(*b, hex(it));

    return builder_to_string(*b);
}

suite :: (name: string) -> string {
    base := output_directory();

    text, ok := read_entire_file(tprint("%/unicode-conformance/%", base, name));

    expect(ok, "run `PYTHONPATH=tools python3 tools/portable/build_portable.py data` first");

    return text;
}

normalization_conformance :: () {
    text := suite("NormalizationTest.txt");

    defer free(text);
    lines := split(text, #char "\n");

    defer free(lines.data);
    cases := 0;

    for line: lines {
        _, body, _ := split_from_left(line, #char "#");
        body = trim(body);
        if !body.count || body[0] == #char "@" continue;

        fields := split(body, #char ";");

        defer free(fields.data);
        columns: [5] string;
        for i: 0..4 columns[i] = codepoints(fields[i]);

        defer for columns free(it);

        for f: 0..3 {
            form := cast(Normalization_Form) f;

            for c: 0..4 {
                expected := 0;
                if f == 0 expected = ifx c < 3 then 1 else 3;
                if f == 1 expected = ifx c < 3 then 2 else 4;
                if f == 2 expected = 3;
                if f == 3 expected = 4;

                b: String_Builder;

                defer free_buffers(*b);
                error := normalize(columns[c], form, *b);

                require(error.kind == .NONE);
                actual := builder_to_string(*b);

                defer free(actual);
                if actual != columns[expected] print("normalization line %, form %, col %\n", line, f, c);

                require(actual == columns[expected]);
                yes, qc_error := is_normalized(columns[c], form);
                if yes != (columns[c] == columns[expected]) print("QC line %, form %, col %, yes %\n", line, f, c, yes);

                require(qc_error.kind == .NONE && yes == (columns[c] == columns[expected]));
            }
        }

        cases += 1;
    }

    require(cases == 20034);
} @test

break_conformance :: (name: string, kind: Segmentation, expected_cases: int) {
    text := suite(name);

    defer free(text);
    lines := split(text, #char "\n");

    defer free(lines.data);
    cases := 0;

    for line: lines {
        _, body, _ := split_from_left(line, #char "#");
        body = trim(body);
        if !body.count continue;

        tokens := split(body, #char " ");

        defer free(tokens.data);
        b: String_Builder;

        defer free_buffers(*b);
        expected: [..] int;

        defer array_free(expected);

        // The text starts a segment, whether the file marks its start `÷` or, as LineBreakTest.txt does, `×`.
        array_add(*expected, 0);

        for tokens {
            if it == "÷" {
                if it_index > 0 array_add(*expected, builder_string_length(*b));
            } else if it != "×" && it.count encode(*b, hex(it));
        }

        input := builder_to_string(*b);

        defer free(input);
        iterator := segments(input, kind);
        found := 1;

        while true {
            start, end, more := next_segment(*iterator);
            if !more break;

            if found >= expected.count print("%: % has a segment too many: %..%\n", name, line, start, end);

            require(found < expected.count);
            if start != expected[found - 1] || end != expected[found] print("%: % at % got %..% expected %..%\n", name, line, found, start, end, expected[found - 1], expected[found]);

            require(start == expected[found - 1] && end == expected[found]);

            if kind == .GRAPHEME {
                reverse, reverse_error := previous_grapheme(input, end);
                require(reverse_error.kind == .NONE && reverse == start);
            }

            found += 1;
        }

        require(iterator.error.kind == .NONE && found == expected.count);
        cases += 1;
    }

    require(cases == expected_cases);
}

line_conformance :: () {
    break_conformance("LineBreakTest.txt", .LINE, 19338);
} @test

grapheme_conformance :: () {
    break_conformance("GraphemeBreakTest.txt", .GRAPHEME, 766);
} @test
word_conformance :: () {
    break_conformance("WordBreakTest.txt", .WORD, 1944);
} @test
sentence_conformance :: () {
    break_conformance("SentenceBreakTest.txt", .SENTENCE, 512);
} @test

normalization_unlisted_scalars :: () {
    text := suite("NormalizationTest.txt");

    defer free(text);
    listed: [..] bool;

    array_resize(*listed, 0x110000);
    defer array_free(listed);
    lines := split(text, #char "\n");

    defer free(lines.data);
    part_one := false;

    for line: lines {
        if starts_with(line, "@Part1") {
            part_one = true;
            continue;
        }

        if starts_with(line, "@Part") part_one = false;
        if !part_one || !line.count || line[0] == #char "#" continue;

        _, field, _ := split_from_left(line, #char ";");
        listed[hex(trim(field))] = true;
    }

    // NUL separators prevent adjacent scalar values from interacting during normalization.
    for block: 0..271 {
        b: String_Builder;

        defer free_buffers(*b);

        for cp: block * 4096..(block + 1) * 4096 - 1 {
            if listed[cp] || (cp >= 0xD800 && cp <= 0xDFFF) continue;
            encode(*b, cast(u32) cp);
            append(*b, #char "\0");
        }

        input := builder_to_string(*b);

        defer free(input);

        for f: 0..3 {
            form := cast(Normalization_Form) f;
            error := normalize(input, form, *b);

            require(error.kind == .NONE);
            output := builder_to_string(*b);

            defer free(output);
            require(output == input);
            yes, qc_error := is_normalized(input, form);

            require(yes && qc_error.kind == .NONE);
        }
    }
} @test

// Marks every code point of the `XXXX` or `XXXX..YYYY` spans of the lines of `file` whose property
// field (the second) is `wanted` with `value`. Fields after `;` are trimmed and `#` starts a comment.
mark_spans :: (widths: [] u8, file: string, wanted: [] string, value: u8) {
    text := suite(file);

    defer free(text);
    lines := split(text, #char "\n");

    defer free(lines.data);

    for line: lines {
        _, body, _ := split_from_left(line, #char "#");
        found, span, rest := split_from_left(trim(body), #char ";");

        if !found continue;

        property := trim(rest);
        matched := false;

        for wanted if it == property matched = true;

        if !matched continue;

        has_range, from, to := split_from_left(trim(span), "..");
        first := hex(from);
        last := first;

        if has_range last = hex(to);

        for cp: first..last widths[cp] = value;
    }
}

// Recomputes every code point's terminal width from the raw UCD files, with this test's own parser,
// and compares it with the generated table. Rule order: zero-width classes, then wide, else 1.
width_conformance :: () {
    widths: [..] u8;

    array_resize(*widths, 0x110000);
    defer array_free(widths);
    for *widths it.* = 1;

    mark_spans(widths, "EastAsianWidth.txt", string.["W", "F"], 2);
    mark_spans(widths, "emoji-data.txt", string.["Emoji_Presentation"], 2);
    mark_spans(widths, "GraphemeBreakProperty.txt", string.["V", "T"], 0);

    data := suite("UnicodeData.txt");

    defer free(data);
    lines := split(data, #char "\n");

    defer free(lines.data);

    for line: lines {
        fields := split(line, #char ";");

        defer free(fields.data);
        if fields.count < 3 continue;

        category := fields[2];
        if category == "Mn" || category == "Me" || category == "Cf" || category == "Cc" || category == "Zl" || category == "Zp" widths[hex(fields[0])] = 0;
    }

    // The soft hyphen is a format character that terminals draw.
    widths[0xAD] = 1;

    wrong := 0;

    for cp: 0..0x10FFFF {
        if cp >= 0xD800 && cp <= 0xDFFF continue;

        got := code_point_width(cast(u32) cp);

        if got != widths[cp] {
            if wrong < 10 print("U+%: width % expected %\n", formatInt(cp, base = 16), got, widths[cp]);
            wrong += 1;
        }
    }

    require(wrong == 0);
} @test

// Each paragraph of `text` shown as one line: the level of each code point, -1 for those rule X9
// removes, and the code points in the order they show, leaving those out.
bidi_line :: (text: string, direction: Text_Direction) -> paragraph_level: int, levels: [..] int, order: [..] int {
    levels, error := bidi_levels(text, direction);

    defer free(*levels);
    require(error.kind == .NONE);

    // The code point that starts at each byte.
    point := NewArray(text.count, int);

    defer array_free(point);
    resolved: [..] int;
    at := 0;

    while at < text.count {
        cp, size := character_utf8_to_utf32(text.data + at, text.count - at);
        c := bidi_class(cp);

        point[at] = resolved.count;
        removed := c == .LRE || c == .RLE || c == .LRO || c == .RLO || c == .PDF || c == .BN;

        array_add(*resolved, ifx removed then -2 else -1);
        at += size;
    }

    order: [..] int;
    runs: [..] Bidi_Run;

    defer array_free(runs);

    for paragraph: levels.paragraphs {
        runs.count = 0;
        require(bidi_runs(levels, paragraph.start, paragraph.end, *runs).kind == .NONE);

        for run: runs {
            first := order.count;

            for run.start..run.end - 1 {
                if (text[it] & 0xC0) == 0x80 || resolved[point[it]] == -2 continue;
                resolved[point[it]] = run.level;
                array_add(*order, point[it]);
            }

            if (run.level & 1) != 0 {
                for 0..(order.count - first) / 2 - 1 swap(*order[first + it], *order[order.count - 1 - it]);
            }
        }
    }

    for *resolved if it.* == -2 it.* = -1;

    paragraph_level := ifx levels.paragraphs.count then cast(int) levels.paragraphs[0].level else 0;

    return paragraph_level, resolved, order;
}

numbers :: (field: string) -> [..] int {
    result: [..] int;
    tokens := split(trim(field), #char " ");

    defer free(tokens.data);

    for tokens {
        if !it.count continue;
        if it == "x" array_add(*result, -1);
        else array_add(*result, string_to_int(it));
    }

    return result;
}

same :: (a: [] int, b: [] int) -> bool {
    if a.count != b.count return false;
    for a if it != b[it_index] return false;
    return true;
}

bidi_character_conformance :: () {
    text := suite("BidiCharacterTest.txt");

    defer free(text);
    lines := split(text, #char "\n");

    defer free(lines.data);
    cases := 0;
    failures := 0;

    for line: lines {
        if !line.count || line[0] == #char "#" continue;

        fields := split(line, #char ";");

        defer free(fields.data);
        input := codepoints(fields[0]);

        defer free(input);
        direction := Text_Direction.[.LEFT_TO_RIGHT, .RIGHT_TO_LEFT, .AUTO][string_to_int(fields[1])];

        expected_levels := numbers(fields[3]);
        expected_order := numbers(fields[4]);

        defer array_free(expected_levels);
        defer array_free(expected_order);

        paragraph_level, levels, order := bidi_line(input, direction);

        defer array_free(levels);
        defer array_free(order);

        if paragraph_level != string_to_int(fields[2]) || !same(levels, expected_levels) || !same(order, expected_order) {
            if failures < 10 print("BidiCharacterTest.txt: %\n  got % % %\n", line, paragraph_level, levels, order);
            failures += 1;
        }

        cases += 1;
    }

    if failures print("BidiCharacterTest.txt: % of % failed\n", failures, cases);

    require(failures == 0 && cases == 91707);
} @test

// A character of each bidi class, for BidiTest.txt, which lists classes.
BIDI_SAMPLES :: u32.[
    0x61, 0x5D0, 0x627, 0x30, 0x2B, 0x24, 0x660, 0x2C, 0x300, 0xAD, 0x2029, 0x09, 0x20, 0x21,
    0x202A, 0x202D, 0x202B, 0x202E, 0x202C, 0x2066, 0x2067, 0x2068, 0x2069,
];

BIDI_NAMES :: string.[
    "L", "R", "AL", "EN", "ES", "ET", "AN", "CS", "NSM", "BN", "B", "S", "WS", "ON",
    "LRE", "LRO", "RLE", "RLO", "PDF", "LRI", "RLI", "FSI", "PDI",
];

bidi_conformance :: () {
    text := suite("BidiTest.txt");

    defer free(text);
    lines := split(text, #char "\n");

    defer free(lines.data);
    cases := 0;
    failures := 0;
    expected_levels: [..] int;
    expected_order: [..] int;

    defer array_free(expected_levels);
    defer array_free(expected_order);

    for line: lines {
        if !line.count || line[0] == #char "#" continue;

        if begins_with(line, "@Levels:") {
            array_free(expected_levels);
            expected_levels = numbers(slice(line, 8, line.count - 8));
            continue;
        }

        if begins_with(line, "@Reorder:") {
            array_free(expected_order);
            expected_order = numbers(slice(line, 9, line.count - 9));
            continue;
        }

        fields := split(line, #char ";");

        defer free(fields.data);
        if fields.count < 2 continue;

        b: String_Builder;
        names := split(trim(fields[0]), #char " ");

        defer free(names.data);

        for names {
            if !it.count continue;

            class := -1;
            for name, index: BIDI_NAMES if name == it class = index;

            require(class >= 0);
            encode(*b, BIDI_SAMPLES[class]);
        }

        input := builder_to_string(*b);

        defer free(input);
        bits := string_to_int(trim(fields[1]));

        for direction: Text_Direction.[.AUTO, .LEFT_TO_RIGHT, .RIGHT_TO_LEFT] {
            if !(bits & (1 << it_index)) continue;

            _, levels, order := bidi_line(input, direction);

            defer array_free(levels);
            defer array_free(order);

            if !same(levels, expected_levels) || !same(order, expected_order) {
                if failures < 10 print("BidiTest.txt: % (%)\n  got % %, expected % %\n", line, direction, levels, order, expected_levels, expected_order);
                failures += 1;
            }

            cases += 1;
        }
    }

    if failures print("BidiTest.txt: % of % failed\n", failures, cases);

    require(failures == 0 && cases == 770241);
} @test @timeout(900) // 770,241 cases; an interpreted run takes minutes
