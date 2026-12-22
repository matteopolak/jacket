// Matches random patterns against random texts and compares every match and capture span with
// what Rust's regex crate found (regex-differential/differential_cases.jai in the output folder, written by
// tools/corpus/gen_regex_corpus.py, which `jacket test` runs first and which needs cargo).
//
//     jaic stdlib/Extensions/Regex/tests/differential.jai -interp

#import "Basic";
Regex :: #import "Extensions/Regex";

Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

#insert #run,host Env_Output_File.read_entire_file(Env_Output.output_path("regex-differential/differential_cases.jai"));

Case :: struct {
    pattern: string;
    text: string;
    expected: string; // "E" if it must not compile; else per match `s-e,s-e,...` (x: no
    // span), separated by spaces, then `|`
}

// The same notation as the expected column.
describe :: (pattern: string, text: string) -> string {
    re, error_ok := Regex.compile(pattern);
    ok := error_ok.kind == .NONE;

    if !ok return "E";

    defer Regex.free(*re);
    builder: String_Builder;

    for caps: Regex.captures_all(*re, text) {
        if it_index append(*builder, " ");

        for 0..caps.slots.count / 2 - 1 {
            if it append(*builder, ",");
            s, e := Regex.span(caps, it);
            if s < 0 append(*builder, "x");
            else print_to_builder(*builder, "%-%", s, e);
        }
    }

    append(*builder, "|");

    return builder_to_string(*builder,, temp);
}

main :: () {
    failures := 0;

    for CASES {
        got := describe(it.pattern, it.text);
        if got != it.expected {
            failures += 1;
            if failures <= 20 print("FAIL: % in %\n    want %\n    got  %\n", it.pattern, it.text, it.expected, got);
        }

        reset_temporary_storage();
    }

    if failures {
        print("% of % differential cases failed\n", failures, CASES.count);
        exit(1);
    }
}

//= exit 0
