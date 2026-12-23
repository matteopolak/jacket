// Trimming, splitting, joining, replacing and whole numbers at their edges.
#import "Basic";
Text :: #import "Extensions/Text";

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;

    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

main :: () {
    // Trimming.
    expect(Text.trim("") == "" && Text.trim("\t\n") == "" && Text.trim("a") == "a", "trim of empty, blank and plain");
    expect(Text.trim_start("  a  ") == "a  " && Text.trim_end("  a  ") == "  a", "one-sided trims");
    expect(Text.trim("--a-b--", "-") == "a-b", "trim keeps the inside");

    // Prefixes, suffixes and containment.
    expect(Text.starts_with("", "") && Text.ends_with("", "") && !Text.starts_with("", "a"), "empty prefix and suffix");
    expect(Text.contains("abc", "") && Text.contains("abc", "bc") && !Text.contains("abc", "cb"), "contains");

    // Splitting.
    parts := Text.split("", ",");

    expect(parts.count == 1 && parts[0] == "", "an empty text is one empty piece");
    Text.free_parts(parts);

    parts = Text.split(",a,", ",");
    expect(parts.count == 3 && parts[0] == "" && parts[1] == "a" && parts[2] == "", "separators at both ends");
    Text.free_parts(parts);

    parts = Text.split("a--b--c", "--");
    expect(parts.count == 3 && parts[2] == "c", "a separator of two bytes");
    Text.free_parts(parts);

    parts = Text.split("a,b,c", ",", 1);
    expect(parts.count == 1 && parts[0] == "a,b,c", "a limit of one keeps the whole text");
    Text.free_parts(parts);

    // Lines.
    lines := Text.split_lines("");

    expect(lines.count == 0, "no lines in an empty text");
    Text.free_parts(lines);

    lines = Text.split_lines("a\n");
    expect(lines.count == 1 && lines[0] == "a", "a final line ending makes no empty line");
    Text.free_parts(lines);

    lines = Text.split_lines("\n\r\n");
    expect(lines.count == 2 && lines[0] == "" && lines[1] == "", "two empty lines");
    Text.free_parts(lines);

    // Joining and replacing.
    joined := Text.join(.[], ",");

    expect(joined == "", "joining nothing");
    free(joined);

    joined = Text.join(.["only"], ",");
    expect(joined == "only", "joining one piece");
    free(joined);

    changed := Text.replace("aaaa", "aa", "b");

    expect(changed == "bb", "replacements do not overlap");
    free(changed);

    changed = Text.replace("a.b.c", ".", "", 1);
    expect(changed == "ab.c", "a limit on replacements");
    free(changed);

    // Case.
    mixed := Text.lower("\xc3\x89A");

    expect(mixed == "\xc3\x89a", "lower leaves UTF-8 alone");
    free(mixed);

    // Numbers at the edges.
    max, ok := Text.parse_int("9223372036854775807");

    expect(ok && max == 0x7FFFFFFFFFFFFFFF, "the largest s64");
    _, ok = Text.parse_int("");
    expect(!ok, "empty text");
    _, ok = Text.parse_int("-");
    expect(!ok, "a sign alone");
    _, ok = Text.parse_int("+-1");
    expect(!ok, "two signs");
    _, ok = Text.parse_int("1_000");
    expect(!ok, "separators are not digits");
    _, ok = Text.parse_int("12", 2);
    expect(!ok, "a digit beyond the base");
    value, ok2 := Text.parse_int("+7");

    expect(ok2 && value == 7, "a plus sign");
    value, ok2 = Text.parse_int("zZ", 36);
    expect(ok2 && value == 35 * 36 + 35, "base 36 in either case");

    // Every base round trips, for values around the extremes.
    for base: 2..36 {
        for sample: s64.[0, 1, -1, 35, 36, 1000003, 0x7FFFFFFFFFFFFFFF, -0x7FFFFFFFFFFFFFFF - 1] {
            text := Text.format_int(sample, base);
            back, good := Text.parse_int(text, base);

            expect(good && back == sample, tprint("% in base % reads back from %", sample, base, text));
            free(text);
        }
    }

    // Padding has no upper bound.
    for min_digits: s64.[0, 1, 64, 79, 80, 81, 500] {
        text := Text.format_int(-5, 2, min_digits);
        digits := ifx min_digits > 3 then min_digits else 3;
        good := text.count == digits + 1 && text[0] == #char "-" && text[text.count - 1] == #char "1";

        for 1..digits - 3 if text[it] != #char "0" good = false;

        expect(good, tprint("% digits of padding give %", min_digits, text));
        free(text);
    }

    big := Text.format_uint(0xFFFFFFFFFFFFFFFF, 16);

    expect(big == "ffffffffffffffff", "the largest u64 in hex");
    back, good := Text.parse_uint(big, 16);

    expect(good && back == 0xFFFFFFFFFFFFFFFF, "and back");
    free(big);

    if failures > 0 {
        print("% checks failed\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
