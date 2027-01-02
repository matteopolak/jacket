// A list of literals is found without the automata. Random lists, matched against random texts,
// must give what the same pattern gives through the DFA: a word boundary or its opposite after it
// changes no match (one of the two always holds) but is a look, which keeps it off the literal search.

#import "Basic";
#import "Extensions/Testing";
Regex :: #import "Extensions/Regex";

// Few letters, so that literals overlap and repeat; `k` and `s` also fold to non-ASCII ones.
ATOMS :: string.["a", "b", "c", "k", "s", "A", " ", "é", "ſ", "\u212A"];
PARTS :: string.["a", "b", "c", "k", "s", "A", " ", "é", "[ab]", "[^a]", "c?", "s??", "(?:ab|a)", "(?i:k)", "(c|cc)", "."];

next :: (seed: *u64, range: int) -> int {
    seed.* = seed.* * 6364136223846793005 + 1442695040888963407;
    return cast(int) ((seed.* >> 33) % cast(u64) range);
}

random_pattern :: (seed: *u64) -> string {
    builder: String_Builder;
    if next(seed, 4) == 0 append(*builder, "(?i)");

    for 0..next(seed, 4) {
        if it append(*builder, "|");
        for 0..next(seed, 5) append(*builder, PARTS[next(seed, PARTS.count - ifx next(seed, 10) == 0 then 0 else 1)]);
    }

    return builder_to_string(*builder,, temp);
}

random_text :: (seed: *u64) -> string {
    builder: String_Builder;
    // Long enough to cross the width of a vector search, now and then.
    for 1..next(seed, ifx next(seed, 8) == 0 then 200 else 30) append(*builder, ATOMS[next(seed, ATOMS.count)]);
    return builder_to_string(*builder,, temp);
}

compare_lists :: (first_seed: u64) {
    seed := first_seed;

    for 1..750 {
        pattern := random_pattern(*seed);
        fast, fast_error := Regex.compile(pattern);
        plain, plain_error := Regex.compile(tprint("(?:%)(?:(?-u:\\b)|(?-u:\\B))", pattern));

        assert(fast_error.kind == .NONE && plain_error.kind == .NONE, "% does not compile", pattern);

        for 1..20 {
            text := random_text(*seed);
            got := Regex.find_all(*fast, text);
            want := Regex.find_all(*plain, text);

            assert(got.count == want.count, "% in `%`: % matches, want %", pattern, text, got.count, want.count);

            for match: got assert(match.start == want[it_index].start && match.end == want[it_index].end, "% in `%`: %..%, want %..%", pattern, text, match.start, match.end, want[it_index].start, want[it_index].end);

            start := next(*seed, text.count + 1);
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

// Four tests, each with lists of its own, so that they run side by side.
lists_match_as_the_automata_do_1 :: (t: *Test) {
    compare_lists(12345);
} @Test

lists_match_as_the_automata_do_2 :: (t: *Test) {
    compare_lists(23456);
} @Test

lists_match_as_the_automata_do_3 :: (t: *Test) {
    compare_lists(34567);
} @Test

lists_match_as_the_automata_do_4 :: (t: *Test) {
    compare_lists(45678);
} @Test
