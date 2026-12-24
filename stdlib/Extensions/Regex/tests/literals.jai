// A list of literals is found without the automata. Random lists, matched against random texts,
// must give what the same pattern gives through the DFA: a word boundary or its opposite after it
// changes no match (one of the two always holds) but is a look, which keeps it off the literal search.

#import "Basic";
Regex :: #import "Extensions/Regex";

// Few letters, so that literals overlap and repeat; `k` and `s` also fold to non-ASCII ones.
ATOMS :: string.["a", "b", "c", "k", "s", "A", " ", "é", "ſ", "\u212A"];
PARTS :: string.["a", "b", "c", "k", "s", "A", " ", "é", "[ab]", "[^a]", "c?", "s??", "(?:ab|a)", "(?i:k)", "(c|cc)", "."];

seed: u64 = 12345;

next :: (range: int) -> int {
    seed = seed * 6364136223846793005 + 1442695040888963407;
    return cast(int) ((seed >> 33) % cast(u64) range);
}

random_pattern :: () -> string {
    builder: String_Builder;
    if next(4) == 0 append(*builder, "(?i)");

    for 0..next(4) {
        if it append(*builder, "|");
        for 0..next(5) append(*builder, PARTS[next(PARTS.count - ifx next(10) == 0 then 0 else 1)]);
    }

    return builder_to_string(*builder,, temp);
}

random_text :: () -> string {
    builder: String_Builder;
    // Long enough to cross the width of a vector search, now and then.
    for 1..next(ifx next(8) == 0 then 200 else 30) append(*builder, ATOMS[next(ATOMS.count)]);
    return builder_to_string(*builder,, temp);
}

main :: () {
    for 1..3000 {
        pattern := random_pattern();
        fast, fast_error := Regex.compile(pattern);
        plain, plain_error := Regex.compile(tprint("(?:%)(?:(?-u:\\b)|(?-u:\\B))", pattern));

        assert(fast_error.kind == .NONE && plain_error.kind == .NONE, "% does not compile", pattern);

        for 1..20 {
            text := random_text();
            got := Regex.find_all(*fast, text);
            want := Regex.find_all(*plain, text);

            assert(got.count == want.count, "% in `%`: % matches, want %", pattern, text, got.count, want.count);

            for match: got assert(match.start == want[it_index].start && match.end == want[it_index].end, "% in `%`: %..%, want %..%", pattern, text, match.start, match.end, want[it_index].start, want[it_index].end);

            start := next(text.count + 1);
            a, found_a := Regex.find(*fast, text, start);
            b, found_b := Regex.find(*plain, text, start);

            assert(found_a == found_b && a.start == b.start && a.end == b.end, "% in `%` from %: %..%, want %..%", pattern, text, start, a.start, a.end, b.start, b.end);
            assert(Regex.is_match(*fast, text, start) == found_b, "% in `%` from %: is_match", pattern, text, start);

            array_free(got);
            array_free(want);
        }

        Regex.free(*fast);
        Regex.free(*plain);
        reset_temporary_storage();
    }
}

//= exit 0
