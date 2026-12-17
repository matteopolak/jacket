// Markus Kuhn's UTF-8 decoder stress test (the `utf8-conformance` folder of the output directory, made by tools/conformance/utf8/fetch.py). Each
// sequence of the file is checked three ways against the values Python's UTF-8 decoder gives:
//
// - `is_valid` says whether the bytes are strictly valid UTF-8.
// - `decode` takes the characters up to the first invalid byte and stops there.
// - `utf8_next_character` of `Unicode` replaces every maximal subpart of an invalid sequence with U+FFFD, the
//   count the Unicode Standard recommends and the WHATWG Encoding Standard requires.
#import "Basic";
#import "File";
#import "Extensions/System";
#import "Extensions/Testing";
Kuhn_Text :: #import "Extensions/Text";
Kuhn_Unicode :: #import "Unicode";

kuhn_hex_number :: (text: string) -> u64 {
    value, ok := Kuhn_Text.parse_uint(text, 16);

    assert(ok, text);

    return value;
}

kuhn_hex_bytes :: (text: string) -> [] u8 {
    result: [..] u8;

    if text == "-" return result;

    for 0..text.count / 2 - 1 array_add(*result, cast(u8) kuhn_hex_number(Kuhn_Text.slice(text, it * 2, it * 2 + 2)));

    return result;
}

kuhn_hex_codes :: (text: string) -> [] u32 {
    result: [..] u32;

    if text == "-" return result;

    parts := Kuhn_Text.split(text, ",");

    defer Kuhn_Text.free_parts(parts);
    for parts array_add(*result, cast(u32) kuhn_hex_number(it));

    return result;
}

kuhn_stress_test :: () {
    text, ok := read_entire_file(tprint("%/utf8-conformance/cases.txt", output_directory()));

    require(ok, "run PYTHONPATH=tools python3 tools/portable/build_portable.py data");
    defer free(text);
    lines := Kuhn_Text.split_lines(text);

    defer Kuhn_Text.free_parts(lines);
    cases: s64;

    for line: lines {
        if !line.count continue;

        fields := Kuhn_Text.split(line, " ");

        defer Kuhn_Text.free_parts(fields);
        require(fields.count == 4, line);

        name := fields[0];
        bytes := kuhn_hex_bytes(fields[1]);
        strict := fields[2] == "1";
        expected := kuhn_hex_codes(fields[3]);

        defer array_reset(*bytes);
        defer array_reset(*expected);
        cases += 1;

        expect_equal(Kuhn_Text.is_valid(bytes), strict, tprint("is_valid %", name));

        // Strict decoding: the valid prefix, then a stop.
        input := string.{ bytes.count, bytes.data };
        at: s64;
        position: s64;
        stopped := false;

        while at < input.count {
            code, size := Kuhn_Text.decode(input, at);

            if size == 0 {
                stopped = true;
                break;
            }

            expect(position < expected.count && code == expected[position], tprint("decode % at %", name, at));
            position += 1;
            at += size;
        }

        expect_equal(stopped, !strict, tprint("decode % stops only on invalid input", name));

        // Replacement: every maximal subpart becomes one U+FFFD.
        rest := input;
        index: s64;

        while rest.count {
            code := Kuhn_Unicode.utf8_next_character(*rest);

            expect(index < expected.count && code == expected[index], tprint("replacement % at code point %", name, index));
            index += 1;
        }

        expect_equal(index, expected.count, tprint("replacement count of %", name));
    }

    expect(cases >= 70, "the suite has its cases");
} @test
