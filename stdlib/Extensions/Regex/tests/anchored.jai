// Random patterns that start with `^`, on random texts, against the same pattern written as
// `q??^...`: it matches the same, but is not seen to be anchored, so both DFAs search it.
//
//     jaic stdlib/Extensions/Regex/tests/anchored.jai -interp

#import "Basic";
Regex :: #import "Extensions/Regex";

PATTERNS :: 300;
TEXTS_PER_PATTERN :: 12;

state: u64 = 0x2545F4914F6CDD1D;

random :: (bound: int) -> int {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return cast(int) (state % cast(u64) bound);
}

ATOMS :: string.["a", "b", "1", " ", "[ab]", "[^ ]", ".", "\\d", "\\w+", "\\b", "x?"];
REPEATS :: string.["", "", "", "*", "+", "?", "*?", "+?", "{2}"];

append_sequence :: (builder: *String_Builder, depth: int) {
    for 1..1 + random(3) {
        if depth < 2 && random(4) == 0 {
            append(builder, ifx random(3) then "(" else "(?:");
            append_sequence(builder, depth + 1);

            if random(3) == 0 {
                append(builder, "|");
                append_sequence(builder, depth + 1);
            }

            append(builder, ")");
        } else {
            atom := ATOMS[random(ATOMS.count)];
            append(builder, atom);
            if atom == "\\b" continue; // cannot be repeated
        }

        append(builder, REPEATS[random(REPEATS.count)]);
    }
}

// Every group's span, `x` for one that took no part.
describe :: (caps: Regex.Regex_Captures) -> string {
    builder: String_Builder;

    for 0..caps.slots.count / 2 - 1 {
        s, e := Regex.span(caps, it);
        if s < 0 append(*builder, "x ");
        else print_to_builder(*builder, "%-% ", s, e);
    }

    return builder_to_string(*builder,, temp);
}

// What `find` and `captures` report for the first match.
first_match :: (re: *Regex.Regex, text: string) -> string {
    match, found := Regex.find(re, text);
    caps, captured := Regex.captures(re, text);

    defer array_free(caps.slots);

    if !found && !captured return "none";

    return tprint("find %-% captures %", match.start, match.end, describe(caps));
}

// Patterns where the match can stop in one place and then go on: what was captured at the last
// place it could stop has to come back when going on leads nowhere.
STOPS :: string.["(a)(?:b(c)d)?", "(?:(a)b)*", "(a+)(?:x(b+))*", "((?:ab)+)", "(a)*?b", "a(b)??", "(\\d+)(?:\\.(\\d+))?$"];

main :: () {
    failures := 0;
    compared := 0;

    for body: STOPS {
        anchored, error := Regex.compile(tprint("^%", body));
        reference, reference_error := Regex.compile(tprint("q??^%", body));

        assert(error.kind == .NONE && reference_error.kind == .NONE, "%", body);

        for text: string.["", "a", "ab", "abc", "abcd", "abab", "aba", "aaxbbxa", "aaxbx", "ababa", "aab", "12", "12.", "12.5", "12.x"] {
            got := first_match(*anchored, text);
            want := first_match(*reference, text);

            if got != want {
                failures += 1;
                print("FAIL: ^% in `%`\n    want %\n    got  %\n", body, text, want, got);
            }
        }

        Regex.free(*anchored);
        Regex.free(*reference);
    }

    for 1..PATTERNS {
        builder: String_Builder;

        append_sequence(*builder, 0);
        if random(3) == 0 append(*builder, "$");

        body := builder_to_string(*builder,, temp);

        anchored, error := Regex.compile(tprint("^%", body));

        if error.kind != .NONE continue;

        reference, reference_error := Regex.compile(tprint("q??^%", body));

        assert(reference_error.kind == .NONE, "%", reference_error.message);

        for 1..TEXTS_PER_PATTERN {
            text := NewArray(random(10), u8,, temp);
            for *text it.* = "ab1 x"[random(5)];

            got := first_match(*anchored, cast(string) text);
            want := first_match(*reference, cast(string) text);

            compared += 1;

            if got != want {
                failures += 1;
                if failures <= 10 print("FAIL: ^% in `%`\n    want %\n    got  %\n", body, cast(string) text, want, got);
            }
        }

        Regex.free(*anchored);
        Regex.free(*reference);
        reset_temporary_storage();
    }

    assert(compared > PATTERNS * TEXTS_PER_PATTERN / 2, "only % comparisons ran", compared);

    if failures {
        print("% of % comparisons failed\n", failures, compared);
        exit(1);
    }
}

//= exit 0
