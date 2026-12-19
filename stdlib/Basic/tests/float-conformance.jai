// test: timeout(600)
// The interpreter parses every line of the corpus files twice, far slower than a native build, so the default limit is too short.
// Ours: float parsing and shortest printing give the bits and digits of two published corpora.
// Float parsing against Nigel Tao's parse-number-fxx-test-data corpus, and shortest printing against exact
// vectors (the `float-conformance` folder of the output directory, made by tools/conformance/float/fetch.py).
//
// Every line of the small corpus files is parsed as `float` and as `float64` and must give the listed bits.
// The large files are there after `python3 tools/conformance/float/fetch.py --full`; the test reads every 64th
// line of them, or every line when JACKET_FLOAT_FULL is set. `shortest.txt` lists float and float64 bit patterns
// with the digits of the shortest decimal that reads back as them: printing in `.SHORTEST` mode must give
// those digits and exponent, and parsing the text must give the bits back.
#import "Basic";
#import "File";
#import "String";
#import "Extensions/System";

SMALL :: string.["exhaustive-float16.txt", "freetype-2-7.txt", "google-wuffs.txt", "ibm-fpgen.txt", "lemire-fast-double-parser.txt", "lemire-fast-float.txt", "more-test-cases.txt", "tencent-rapidjson.txt"];
LARGE :: string.["google-double-conversion.txt", "remyoudompheng-fptest-0.txt", "remyoudompheng-fptest-1.txt", "remyoudompheng-fptest-2.txt", "remyoudompheng-fptest-3.txt", "ulfjack-ryu.txt"];

failures: s64;

data_path :: (name: string) -> string {
    return tprint("%/float-conformance/%", output_directory(), name);
}

fail :: (message: string) {
    failures += 1;

    if failures <= 20 print("FAIL: %\n", message);
}

hex_value :: (text: string) -> u64 {
    value: u64;

    for text {
        digit: u64;

        if it >= #char "0" && it <= #char "9" digit = it - #char "0";
        else if it >= #char "a" && it <= #char "f" digit = it - #char "a" + 10;
        else if it >= #char "A" && it <= #char "F" digit = it - #char "A" + 10;
        else {
            fail(tprint("not a hex digit in `%`", text));
            return 0;
        }

        value = value * 16 + digit;
    }

    return value;
}

// The next space-separated field of `line` from `at`; `at` moves past it.
field :: (line: string, at: *s64) -> string {
    start := at.*;

    while at.* < line.count && line[at.*] != #char " " at.* += 1;

    result := string.{ at.* - start, line.data + start };

    at.* += 1;

    return result;
}

check_parse :: (path: string, step: s64) -> s64 {
    text, ok := read_entire_file(path);

    if !ok return 0;

    defer free(text);
    lines := split(text, "\n");

    defer array_free(lines);
    count: s64;

    for lines {
        if !it.count || it[0] == #char "#" continue;
        if it_index % step != 0 continue;

        at: s64;

        field(it, *at);

        bits32 := hex_value(field(it, *at));
        bits64 := hex_value(field(it, *at));
        number := string.{ it.count - at, it.data + at };

        count += 1;

        single, single_ok, single_rest := string_to_float(number);
        double, double_ok, double_rest := string_to_float64(number);

        if !single_ok || single_rest.count fail(tprint("float parse of `%` stopped: ok %, rest `%`", number, single_ok, single_rest));
        else if (cast(*u32) *single).* != cast(u32) bits32 fail(tprint("float `%`: got %, want %", number, formatInt((cast(*u32) *single).*, base = 16), formatInt(bits32, base = 16)));

        if !double_ok || double_rest.count fail(tprint("float64 parse of `%` stopped: ok %, rest `%`", number, double_ok, double_rest));
        else if (cast(*u64) *double).* != bits64 fail(tprint("float64 `%`: got %, want %", number, formatInt((cast(*u64) *double).*, base = 16), formatInt(bits64, base = 16)));
    }

    return count;
}

// The digits of `text` without leading or trailing zeros and the decimal exponent of the first one.
normalize :: (text: string) -> digits: string, exponent: s64 {
    digits: [..] u8;
    point := -1;
    exponent: s64;
    i: s64;

    if i < text.count && (text[i] == #char "-" || text[i] == #char "+") i += 1;

    while i < text.count && text[i] != #char "e" && text[i] != #char "E" {
        if text[i] == #char "." point = digits.count;
        else array_add(*digits, text[i]);

        i += 1;
    }

    if point < 0 point = digits.count;

    if i < text.count {
        value, ok := string_to_int(string.{ text.count - i - 1, text.data + i + 1 });

        if ok exponent = value;
    }

    first: s64;

    while first < digits.count && digits[first] == #char "0" first += 1;

    last := digits.count;

    while last > first && digits[last - 1] == #char "0" last -= 1;

    result := copy_string(string.{ last - first, digits.data + first });

    array_free(digits);

    return result, point + exponent - 1 - first;
}

check_shortest :: (path: string) -> s64 {
    text, ok := read_entire_file(path);

    if !ok return 0;

    defer free(text);
    lines := split(text, "\n");

    defer array_free(lines);
    count: s64;

    for lines {
        if !it.count continue;

        at: s64;
        width := field(it, *at);
        bits := hex_value(field(it, *at));
        digits := field(it, *at);
        exponent, exponent_ok := string_to_int(field(it, *at));

        count += 1;

        printed: string;

        if width == "32" {
            narrow := cast,trunc(u32) bits;
            value := (cast(*float32) *narrow).*;

            printed = sprint("%", formatFloat(value, mode = .SHORTEST));
        } else {
            value := (cast(*float64) *bits).*;

            printed = sprint("%", formatFloat(value, mode = .SHORTEST));
        }

        defer free(printed);
        got_digits, got_exponent := normalize(printed);

        defer free(got_digits);

        if !exponent_ok || got_digits != digits || got_exponent != exponent fail(tprint("shortest of % %: got `%`, want digits % exponent %", width, formatInt(bits, base = 16), printed, digits, exponent));

        if width == "32" {
            back, back_ok, back_rest := string_to_float(printed);

            if !back_ok || back_rest.count || (cast(*u32) *back).* != cast(u32) bits fail(tprint("`%` does not read back as float %", printed, formatInt(bits, base = 16)));
        } else {
            back, back_ok, back_rest := string_to_float64(printed);

            if !back_ok || back_rest.count || (cast(*u64) *back).* != bits fail(tprint("`%` does not read back as float64 %", printed, formatInt(bits, base = 16)));
        }
    }

    return count;
}

main :: () {
    full := has_environment_variable("JACKET_FLOAT_FULL");
    parsed: s64;
    sampled: s64;

    for SMALL parsed += check_parse(data_path(it), 1);

    if parsed == 0 {
        print("no data: run PYTHONPATH=tools python3 tools/portable/build_portable.py data\n");
        exit(1);
    }

    for LARGE sampled += check_parse(data_path(it), ifx full then 1 else 64);

    shortest := check_shortest(data_path("shortest.txt"));

    if shortest == 0 {
        print("no shortest.txt: run PYTHONPATH=tools python3 tools/portable/build_portable.py data\n");
        exit(1);
    }

    if failures {
        print("% failures\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
