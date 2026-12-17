// inflate against streams whose outcome another implementation decided (the `deflate-conformance` folder of the output directory, made by
// tools/deflate_conformance/fetch.py): the inf() cases of zlib's coverage test, the streams of Go's compress/flate
// test data, and streams made and damaged with Python's zlib. A case must be accepted with the same length,
// CRC-32 and Adler-32 of output, or rejected with the same kind of error.
//
//     jaic stdlib/Extensions/Deflate/tests/conformance.jai -interp

#load "support/helpers.jai";
#import "File";
#import "String";
#import "Extensions/System";

hex_digit :: (c: u8) -> u8 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";

    return c - #char "a" + 10;
}

from_hex :: (text: string) -> [] u8 {
    if text == "-" return .[];

    result := NewArray(text.count / 2, u8);

    for 0..result.count - 1 result[it] = hex_digit(text[it * 2]) * 16 + hex_digit(text[it * 2 + 1]);

    return result;
}

hex_number :: (text: string) -> u32 {
    value: u32;

    for text value = value * 16 + hex_digit(it);

    return value;
}

expected_kind :: (outcome: string) -> Deflate_Error_Kind {
    if outcome == {
        case "ok"; return .NONE;
        case "corrupt"; return .CORRUPT;
        case "truncated"; return .TRUNCATED;
        case "checksum"; return .CHECKSUM;
        case "trailing"; return .TRAILING_DATA;
        case "unsupported"; return .UNSUPPORTED;
    }

    check(false, tprint("unknown outcome `%`", outcome));

    return .NONE;
}

conformance :: () {
    text, found := read_entire_file(tprint("%/deflate-conformance/cases.txt", output_directory()));

    assert(found, "no cases: build them with `PYTHONPATH=tools python3 tools/portable/build_portable.py data`");
    defer free(text);
    lines := split(text, "\n");

    defer array_free(lines);
    cases: s64;

    for lines {
        if !it.count continue;

        fields := split(it, " ");

        defer array_free(fields);
        assert(fields.count == 7, it);

        name := fields[0];
        container: Deflate_Container;

        if fields[1] == "raw" container = .RAW;
        else if fields[1] == "zlib" container = .ZLIB;
        else container = .GZIP;

        want := expected_kind(fields[2]);
        stream := from_hex(fields[3]);

        defer array_free(stream);
        cases += 1;

        output, error := inflate(stream, container);

        defer if output.data free(output.data);
        check(error.kind == want, tprint("%: got % (%), want %", name, error.kind, error.message, want));

        if want != .NONE || error.kind != .NONE continue;

        length, _ := string_to_int(fields[4]);

        check(output.count == length, tprint("%: % bytes, want %", name, output.count, length));
        check(crc32(output) == hex_number(fields[5]), tprint("%: wrong CRC-32", name));
        check(adler32(output) == hex_number(fields[6]), tprint("%: wrong Adler-32", name));

        // Into a buffer of exactly the output's size (a gzip stream of several members is [inflate]'s alone).
        if container != .GZIP || error.kind == .NONE {
            buffer := NewArray(max(length, 1), u8);

            defer array_free(buffer);
            written, into_error := inflate_into(stream, buffer, container);

            if into_error.kind == .NONE {
                check(written == length && crc32(.{ written, buffer.data }) == hex_number(fields[5]), tprint("%: inflate_into differs", name));
            }
        }
    }

    check(cases >= 300, "the cases are all there");
}

main :: () {
    conformance();

    assert(failures == 0);
    print("ok\n");
}

//= exit 0
