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

    expect(ok, "run `python3 tools/portable/build_portable.py data` first");

    return text;
}

// Every line of the file for `forms`; two forms a test, so that the tests run side by side.
check_normalization :: (forms: [] Normalization_Form) {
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

        for form: forms {
            f := cast(int) form;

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
}

CANONICAL_FORMS :: Normalization_Form.[.NFC, .NFD];
COMPATIBILITY_FORMS :: Normalization_Form.[.NFKC, .NFKD];

canonical_normalization_conformance :: () {
    check_normalization(CANONICAL_FORMS);
} @Test

compatibility_normalization_conformance :: () {
    check_normalization(COMPATIBILITY_FORMS);
} @Test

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
} @Test

grapheme_conformance :: () {
    break_conformance("GraphemeBreakTest.txt", .GRAPHEME, 766);
} @Test
word_conformance :: () {
    break_conformance("WordBreakTest.txt", .WORD, 1944);
} @Test
sentence_conformance :: () {
    break_conformance("SentenceBreakTest.txt", .SENTENCE, 512);
} @Test

// A scalar value that the file does not list normalizes to itself in each of `forms`.
check_unlisted_scalars :: (forms: [] Normalization_Form) {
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

        for form: forms {
            error := normalize(input, form, *b);

            require(error.kind == .NONE);
            output := builder_to_string(*b);

            defer free(output);
            require(output == input);
            yes, qc_error := is_normalized(input, form);

            require(yes && qc_error.kind == .NONE);
        }
    }
}

canonical_normalization_unlisted_scalars :: () {
    check_unlisted_scalars(CANONICAL_FORMS);
} @Test

compatibility_normalization_unlisted_scalars :: () {
    check_unlisted_scalars(COMPATIBILITY_FORMS);
} @Test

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
} @Test

// The code point that starts at byte `at` of valid UTF-8 text, and how many bytes it takes.
code_point :: (text: string, at: int) -> u32, int {
    lead := text[at];

    if lead < 0x80 return lead, 1;
    if lead < 0xE0 return ((cast(u32) (lead & 0x1F)) << 6) | (text[at + 1] & 0x3F), 2;

    if lead < 0xF0 {
        return ((cast(u32) (lead & 0x0F)) << 12) | ((cast(u32) (text[at + 1] & 0x3F)) << 6) | (text[at + 2] & 0x3F), 3;
    }

    return ((cast(u32) (lead & 0x07)) << 18) | ((cast(u32) (text[at + 1] & 0x3F)) << 12) | ((cast(u32) (text[at + 2] & 0x3F)) << 6) | (text[at + 3] & 0x3F), 4;
}

// The arrays `bidi_line` fills, kept from one case to the next so that a run of cases allocates only
// while they grow.
Bidi_Line :: struct {
    point: [..] int; // the code point that starts at each byte
    runs: [..] Bidi_Run;
    levels: [..] int;
    order: [..] int;
}

free_line :: (line: *Bidi_Line) {
    array_free(line.point);
    array_free(line.runs);
    array_free(line.levels);
    array_free(line.order);
}

// Each paragraph of `text` shown as one line: fills `line.levels` with the level of each code point, -1
// for those rule X9 removes, and `line.order` with the code points in the order they show, leaving
// those out. Returns the first paragraph's level.
bidi_line :: (line: *Bidi_Line, text: string, direction: Text_Direction) -> paragraph_level: int {
    levels, error := bidi_levels(text, direction);

    defer free(*levels);
    require(error.kind == .NONE);

    // There is room for one entry of each array per byte, so none of them grows below.
    if line.point.allocated < text.count {
        array_reserve(*line.point, text.count);
        array_reserve(*line.levels, text.count);
        array_reserve(*line.order, text.count);
    }

    line.point.count = text.count;
    line.levels.count = 0;
    line.order.count = 0;

    at := 0;

    while at < text.count {
        cp, size := code_point(text, at);
        c := bidi_class(cp);
        removed := c == .LRE || c == .RLE || c == .LRO || c == .RLO || c == .PDF || c == .BN;

        line.point[at] = line.levels.count;
        line.levels.data[line.levels.count] = ifx removed then -2 else -1;
        line.levels.count += 1;
        at += size;
    }

    for paragraph: levels.paragraphs {
        line.runs.count = 0;
        require(bidi_runs(levels, paragraph.start, paragraph.end, *line.runs).kind == .NONE);

        for run: line.runs {
            first := line.order.count;

            for run.start..run.end - 1 {
                if (text[it] & 0xC0) == 0x80 || line.levels[line.point[it]] == -2 continue;
                line.levels[line.point[it]] = run.level;
                line.order.data[line.order.count] = line.point[it];
                line.order.count += 1;
            }

            if (run.level & 1) != 0 {
                for 0..(line.order.count - first) / 2 - 1 swap(*line.order[first + it], *line.order[line.order.count - 1 - it]);
            }
        }
    }

    for *line.levels if it.* == -2 it.* = -1;

    return ifx levels.paragraphs.count then cast(int) levels.paragraphs[0].level else 0;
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

// Every `parts`-th case of BidiCharacterTest.txt, from the case `part`, so that the tests of the parts run side by side.
check_bidi_characters :: (part: int, parts: int, expected_cases: int) {
    text := suite("BidiCharacterTest.txt");

    defer free(text);
    lines := split(text, #char "\n");

    defer free(lines.data);
    seen := 0;
    cases := 0;
    failures := 0;
    shown: Bidi_Line;

    defer free_line(*shown);

    for line: lines {
        if !line.count || line[0] == #char "#" continue;

        seen += 1;
        if (seen - 1) % parts != part continue;

        fields := split(line, #char ";");

        defer free(fields.data);
        input := codepoints(fields[0]);

        defer free(input);
        direction := Text_Direction.[.LEFT_TO_RIGHT, .RIGHT_TO_LEFT, .AUTO][string_to_int(fields[1])];

        expected_levels := numbers(fields[3]);
        expected_order := numbers(fields[4]);

        defer array_free(expected_levels);
        defer array_free(expected_order);

        paragraph_level := bidi_line(*shown, input, direction);

        if paragraph_level != string_to_int(fields[2]) || !same(shown.levels, expected_levels) || !same(shown.order, expected_order) {
            if failures < 10 print("BidiCharacterTest.txt: %\n  got % % %\n", line, paragraph_level, shown.levels, shown.order);
            failures += 1;
        }

        cases += 1;
    }

    if failures print("BidiCharacterTest.txt: % of % failed\n", failures, cases);

    require(failures == 0 && seen == 91707 && cases == expected_cases);
}

bidi_character_conformance_1 :: () {
    check_bidi_characters(0, 2, 45854);
} @Test

bidi_character_conformance_2 :: () {
    check_bidi_characters(1, 2, 45853);
} @Test

// A character of each bidi class, for BidiTest.txt, which lists classes.
BIDI_SAMPLES :: u32.[
    0x61, 0x5D0, 0x627, 0x30, 0x2B, 0x24, 0x660, 0x2C, 0x300, 0xAD, 0x2029, 0x09, 0x20, 0x21,
    0x202A, 0x202D, 0x202B, 0x202E, 0x202C, 0x2066, 0x2067, 0x2068, 0x2069,
];

BIDI_NAMES :: string.[
    "L", "R", "AL", "EN", "ES", "ET", "AN", "CS", "NSM", "BN", "B", "S", "WS", "ON",
    "LRE", "LRO", "RLE", "RLO", "PDF", "LRI", "RLI", "FSI", "PDI",
];

// The index in `BIDI_NAMES` of the class `name` (the names of BidiTest.txt, one to three letters), told
// apart by their first letters; -1 for any other.
class_index :: (name: string) -> int {
    if !name.count return -1;

    second: u8 = ifx name.count > 1 then name[1] else 0;
    third: u8 = ifx name.count > 2 then name[2] else 0;

    if name[0] == {
        case #char "L"; return ifx name.count == 1 then 0 else ifx third == #char "E" then 14 else ifx third == #char "O" then 15 else 19;
        case #char "R"; return ifx name.count == 1 then 1 else ifx third == #char "E" then 16 else ifx third == #char "O" then 17 else 20;
        case #char "A"; return ifx second == #char "L" then 2 else 6;
        case #char "E"; return ifx second == #char "N" then 3 else ifx second == #char "S" then 4 else 5;
        case #char "C"; return 7;
        case #char "N"; return 8;
        case #char "B"; return ifx name.count == 1 then 10 else 9;
        case #char "S"; return 11;
        case #char "W"; return 12;
        case #char "O"; return 13;
        case #char "F"; return 21;
        case #char "P"; return ifx third == #char "F" then 18 else 22;
    }

    return -1;
}

// Adds the UTF-8 of the sample of each class named in `names` to `input`: the part of a BidiTest.txt line
// before its `;`.
append_classes :: (input: *[..] u8, samples: [] string, names: string) {
    at := 0;

    while at < names.count {
        if names[at] == #char " " {
            at += 1;
            continue;
        }

        end := at;
        while end < names.count && names[end] != #char " " end += 1;

        class := class_index(string.{ end - at, names.data + at });

        require(class >= 0);
        for samples[class] array_add(input, it);

        at = end;
    }
}

// The number in the digits at the start of `text`.
leading_number :: (text: string) -> int {
    value := 0;
    at := 0;

    while at < text.count && text[at] == #char " " at += 1;

    while at < text.count && text[at] >= #char "0" && text[at] <= #char "9" {
        value = value * 10 + (text[at] - #char "0");
        at += 1;
    }

    return value;
}

// Every `parts`-th line of cases in BidiTest.txt, from the line `part`, so that the tests of the parts run side by side.
check_bidi_classes :: (part: int, parts: int, expected_cases: int) {
    text := suite("BidiTest.txt");

    defer free(text);
    seen := 0;
    cases := 0;
    failures := 0;
    expected_levels: [..] int;
    expected_order: [..] int;
    input: [..] u8;
    shown: Bidi_Line;

    defer array_free(expected_levels);
    defer array_free(expected_order);
    defer array_free(input);
    defer free_line(*shown);

    // The text of each class's sample; the class names find them (`class_index`).
    samples: [BIDI_SAMPLES.count] string;

    for BIDI_SAMPLES {
        b: String_Builder;

        encode(*b, it);
        samples[it_index] = builder_to_string(*b);
        require(class_index(BIDI_NAMES[it_index]) == it_index);
    }

    defer for samples free(it);

    at := 0;

    while at < text.count {
        end := find_index_from_left(text, #char "\n", at);
        if end < 0 end = text.count;

        line := string.{ end - at, text.data + at };

        at = end + 1;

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

        semicolon := find_index_from_left(line, #char ";");
        if semicolon < 0 continue;

        seen += 1;
        if (seen - 1) % parts != part continue;

        input.count = 0;
        append_classes(*input, samples, string.{ semicolon, line.data });

        text_of_input := string.{ input.count, input.data };
        bits := leading_number(string.{ line.count - semicolon - 1, line.data + semicolon + 1 });

        for direction: Text_Direction.[.AUTO, .LEFT_TO_RIGHT, .RIGHT_TO_LEFT] {
            if !(bits & (1 << it_index)) continue;

            bidi_line(*shown, text_of_input, direction);

            if !same(shown.levels, expected_levels) || !same(shown.order, expected_order) {
                if failures < 10 print("BidiTest.txt: % (%)\n  got % %, expected % %\n", line, direction, shown.levels, shown.order, expected_levels, expected_order);
                failures += 1;
            }

            cases += 1;
        }
    }

    if failures print("BidiTest.txt: % of % failed\n", failures, cases);

    require(failures == 0 && cases == expected_cases);
}

bidi_conformance_1 :: () {
    check_bidi_classes(0, 4, 192642);
} @Test

bidi_conformance_2 :: () {
    check_bidi_classes(1, 4, 192582);
} @Test

bidi_conformance_3 :: () {
    check_bidi_classes(2, 4, 192481);
} @Test

bidi_conformance_4 :: () {
    check_bidi_classes(3, 4, 192536);
} @Test
