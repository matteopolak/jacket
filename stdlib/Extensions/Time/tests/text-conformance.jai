// Date, date-time and time text against the JSON Schema Test Suite's lists of valid and invalid RFC 3339 strings
// and the examples of RFC 3339 section 5.8 (the `time-text-conformance` folder of the output directory, made by tools/time_conformance/text_suite.py).
// A valid string must parse, an invalid one must not, and a valid date-time must give the instant listed and format
// back to the canonical text listed.
#import "Basic";
#import "File";
#import "String";
#import "Extensions/System";
#import "Extensions/Testing";
Text_Conformance_Time :: #import "Extensions/Time";

ttc_hex_digit :: (c: u8) -> u8 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";

    return c - #char "a" + 10;
}

ttc_unhex :: (text: string) -> string {
    if text == "-" return "";

    result := alloc_string(text.count / 2);

    for 0..result.count - 1 result[it] = ttc_hex_digit(text[it * 2]) * 16 + ttc_hex_digit(text[it * 2 + 1]);

    return result;
}

time_text_conformance :: () {
    text, found := read_entire_file(tprint("%/time-text-conformance/cases.txt", output_directory()));

    require(found, "run PYTHONPATH=tools python3 tools/portable/build_portable.py data");
    defer free(text);
    lines := split(text, "\n");

    defer array_free(lines);
    cases: s64;

    for lines {
        fields := split(it, " ");

        defer array_free(fields);

        if fields.count != 7 continue;

        input := ttc_unhex(fields[2]);

        defer free(input);
        valid := fields[1] == "1";
        label := tprint("% `%` (%)", fields[0], input, fields[6]);

        cases += 1;

        if fields[0] == "date" {
            _, error := Text_Conformance_Time.parse(Text_Conformance_Time.Date, input);

            expect_equal(error.kind == .NONE, valid, label);
        } else if fields[0] == "time" {
            _, error := Text_Conformance_Time.parse(Text_Conformance_Time.Time_Of_Day, input);

            expect_equal(error.kind == .NONE, valid, label);
        } else {
            instant, error := Text_Conformance_Time.parse(Text_Conformance_Time.Timestamp, input);

            expect_equal(error.kind == .NONE, valid, label);

            if !valid || error.kind != .NONE || fields[3] == "-" continue;

            seconds, _ := string_to_int(fields[3]);
            nanoseconds, _ := string_to_int(fields[4]);

            expect_equal(instant.seconds, seconds, label);
            expect_equal(instant.nanoseconds, nanoseconds, label);

            builder: String_Builder;

            defer free_buffers(*builder);
            format_error := Text_Conformance_Time.format(*builder, instant);

            expect_equal(format_error.kind, Text_Conformance_Time.Time_Error_Kind.NONE, label);

            formatted := builder_to_string(*builder);

            defer free(formatted);
            expect_equal(formatted, fields[5], label);

            again, again_error := Text_Conformance_Time.parse(Text_Conformance_Time.Timestamp, formatted);

            expect(again_error.kind == .NONE && again.seconds == seconds && again.nanoseconds == nanoseconds, label);
        }
    }

    expect(cases == 138, "the cases are all there");
} @test
