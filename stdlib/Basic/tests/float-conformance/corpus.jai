// The checks of the `float-conformance` tests: every line natively, a sample for the interpreter.
#import "Basic";
#import "File";
#import "Extensions/System";

SMALL :: string.["exhaustive-float16.txt", "freetype-2-7.txt", "google-wuffs.txt", "ibm-fpgen.txt", "lemire-fast-double-parser.txt", "lemire-fast-float.txt", "more-test-cases.txt", "tencent-rapidjson.txt"];
LARGE :: string.["google-double-conversion.txt", "remyoudompheng-fptest-0.txt", "remyoudompheng-fptest-1.txt", "remyoudompheng-fptest-2.txt", "remyoudompheng-fptest-3.txt", "ulfjack-ryu.txt"];

// How many lines of each case class a sampled run checks: the first `FIRST` of the class, then one in `EVERY`.
// A class that has `FIRST` lines or fewer is checked whole. `EVERY` is 1 for a run that checks every line.
Sampling :: struct {
    first: s64;
    every: s64;
}

EVERYTHING :: Sampling.{ first = 0, every = 1 };

CLASSES :: 64;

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

// The next line of `text` from `at`, without its newline; `at` moves past it. A byte scan beats `split` here: the
// interpreter runs the vector searches that `split` uses one lane at a time.
next_line :: (text: string, at: *s64) -> string {
    start := at.*;
    end := start;

    while end < text.count && text[end] != #char "\n" end += 1;

    at.* = end + 1;

    return string.{ end - start, text.data + start };
}

// Whether the line of class `class` is checked: `counts` holds how many lines of each class came before.
wanted :: (counts: *[CLASSES] s64, class: s64, sampling: Sampling) -> bool {
    seen := counts.*[class];

    counts.*[class] += 1;

    if sampling.every <= 1 return true;

    return seen < sampling.first || (seen - sampling.first) % sampling.every == 0;
}

// 0 for a zero or subnormal value, 1 for a normal one, 2 for an infinity or NaN; `exponent` is the biased exponent and
// `top` the largest one.
magnitude_class :: (exponent: u64, top: u64) -> s64 {
    if exponent == 0 return 0;
    if exponent == top return 2;

    return 1;
}

// The class of a parse line: what its `float` and `float64` bits are (zero or subnormal, normal, infinite), how many
// significant digits the text has (up to 15, which the fast path reads; 16 to 19, which fit a word; more, which only the
// exact path reads) and whether it has an exponent.
parse_class :: (bits32: u64, bits64: u64, number: string) -> s64 {
    narrow := magnitude_class((bits32 >> 23) & 0xff, 0xff);
    wide := magnitude_class((bits64 >> 52) & 0x7ff, 0x7ff);
    significant: s64;
    exponent := 0;

    for number {
        if it == #char "e" || it == #char "E" {
            exponent = 1;
            break;
        }

        if it >= #char "1" && it <= #char "9" || (it == #char "0" && significant > 0) significant += 1;
    }

    digits := ifx significant <= 15 then 0 else ifx significant <= 19 then 1 else 2;

    return ((wide * 3 + narrow) * 3 + digits) * 2 + exponent;
}

check_parse :: (path: string, step: s64, sampling: Sampling) -> s64 {
    text, ok := read_entire_file(path);

    if !ok return 0;

    defer free(text);
    counts: [CLASSES] s64;
    count: s64;
    position: s64;
    index: s64;

    while position < text.count {
        it := next_line(text, *position);

        index += 1;

        if !it.count || it[0] == #char "#" continue;
        if (index - 1) % step != 0 continue;

        at: s64;

        field(it, *at);

        bits32 := hex_value(field(it, *at));
        bits64 := hex_value(field(it, *at));
        number := string.{ it.count - at, it.data + at };

        if !wanted(*counts, parse_class(bits32, bits64, number), sampling) continue;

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

// The class of a shortest-printing vector: its width, where its exponent lies (zero or subnormal, the lower, middle or
// upper third of the normal range, infinity or NaN) and how many digits the shortest form has (1, 2 to 8, 9 to 15, more).
shortest_class :: (wide: bool, bits: u64, digits: string) -> s64 {
    top: u64 = ifx wide then 0x7ff else 0xff;
    exponent := ifx wide then (bits >> 52) & 0x7ff else (bits >> 23) & 0xff;
    place := ifx exponent == 0 then 0 else ifx exponent == top then 4 else 1 + cast(s64) (exponent * 3 / top);
    length := ifx digits.count <= 1 then 0 else ifx digits.count <= 8 then 1 else ifx digits.count <= 15 then 2 else 3;

    return ((ifx wide then 1 else 0) * 5 + place) * 4 + length;
}

// The vectors of the shortest-printing file that one test checks: `width` is "32", "64" or empty for both, and of
// those the run takes every `parts`th line, starting at `part`.
Share :: struct {
    width: string;
    part: s64;
    parts: s64 = 1;
}

check_shortest :: (path: string, sampling: Sampling, share: Share) -> s64 {
    text, ok := read_entire_file(path);

    if !ok return 0;

    defer free(text);
    counts: [CLASSES] s64;
    count: s64;
    position: s64;
    index: s64;

    while position < text.count {
        it := next_line(text, *position);

        if !it.count continue;

        at: s64;
        width := field(it, *at);

        if share.width && width != share.width continue;

        index += 1;

        if (index - 1) % share.parts != share.part continue;

        bits := hex_value(field(it, *at));
        digits := field(it, *at);
        exponent, exponent_ok := string_to_int(field(it, *at));

        if !wanted(*counts, shortest_class(width != "32", bits, digits), sampling) continue;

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

// Exits 1 when a check failed, else says `ok`.
report :: () {
    if failures {
        print("% failures\n", failures);
        exit(1);
    }

    print("ok\n");
}

// Parses every line of the small files and `large_step` of the large ones, or `small` and `large` of the lines of each
// class. Exits 1 when the corpora are missing.
run_parse :: (small: Sampling, large_step: s64, large: Sampling) {
    parsed: s64;
    sampled: s64;

    for SMALL parsed += check_parse(data_path(it), 1, small);

    if parsed == 0 {
        print("no data: run python3 tools/portable/build_portable.py data\n");
        exit(1);
    }

    for LARGE sampled += check_parse(data_path(it), large_step, large);
}

run_shortest :: (sampling: Sampling, share: Share) {
    if check_shortest(data_path("shortest.txt"), sampling, share) == 0 {
        print("no shortest.txt: run python3 tools/portable/build_portable.py data\n");
        exit(1);
    }
}
