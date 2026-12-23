// The 16-byte and the 32-byte version of every dispatched search against a plain loop. The module
// is loaded into this program instead of imported, to reach both versions; the program calls
// them directly, so the 32-byte one runs here whatever the processor, and the table that picks
// one by processor is not involved.
//
//     jaic stdlib/Extensions/Text/tests/variants.jai -interp

#import "Basic";
#import "Random";
#load "../module.jai";

failures := 0;

// The 32-byte versions are compiled for AVX2: on x64 they only run where the processor has it.
wide_ok: bool;

// `what` is evaluated only when the check fails: formatting a message for every check takes most
// of an interpreted run.
check :: (condition: bool, what: Code, loc := #caller_location) #expand {
    if !condition report(#insert what, loc);
}

report :: (what: string, loc: Source_Code_Location) {
    if failures < 20 print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

naive_find_any :: (text: string, set: [] u8, start: int) -> int {
    for i: max(start, 0)..text.count - 1 for set if text[i] == it return i;
    return -1;
}

naive_find_last_any :: (text: string, set: [] u8, end: int) -> int {
    if end < 0 || end > text.count end = text.count;

    i := end - 1;
    while i >= 0 {
        for set if text[i] == it return i;
        i -= 1;
    }

    return -1;
}

naive_find_other :: (text: string, byte: u8, start: int) -> int {
    for i: max(start, 0)..text.count - 1 if text[i] != byte return i;
    return -1;
}

naive_find_last_other :: (text: string, byte: u8, end: int) -> int {
    if end < 0 || end > text.count end = text.count;
    for < i: 0..end - 1 if text[i] != byte return i;
    return -1;
}

naive_find :: (text: string, needle: string, start: int) -> int {
    i := max(start, 0);

    while i + needle.count <= text.count {
        if memcmp(text.data + i, needle.data, needle.count) == 0 return i;
        i += 1;
    }

    return -1;
}

naive_find_last :: (text: string, needle: string, end: int) -> int {
    if end < 0 || end > text.count end = text.count;

    i := end - needle.count;
    while i >= 0 {
        if memcmp(text.data + i, needle.data, needle.count) == 0 return i;
        i -= 1;
    }

    return -1;
}

naive_count :: (text: string, byte: u8) -> int {
    total := 0;
    for text if it == byte total += 1;
    return total;
}

random_text :: (count: int, alphabet: string) -> string {
    text := alloc_string(count,, temp);
    for 0..count - 1 text[it] = alphabet[random_get() % cast(u64) alphabet.count];
    return text;
}

bytes :: () {
    for round: 0..60 {
        alphabet := ifx round % 3 == 0 then "ab" else ifx round % 3 == 1 then "abcdefgh\n" else "abcdefghijklmnopqrstuvwxyz0123456789 \n\x00\xFF";
        // Up to a few hundred bytes covers every mix of 128-byte rounds, single chunks and tails.
        size := cast(int) (random_get() % 400);
        text := random_text(size, alphabet);
        a := alphabet[random_get() % cast(u64) alphabet.count];
        b := alphabet[random_get() % cast(u64) alphabet.count];
        c: u8 = #char "z";

        for start: -1..size + 1 {
            expected_one := naive_find_any(text, .[a], start);
            expected_two := naive_find_any(text, .[a, b], start);
            expected_three := naive_find_any(text, .[a, b, c], start);

            check(find_byte_narrow(text, a, start) == expected_one, tprint("find narrow in % from %", text, start));
            check(!wide_ok || find_byte_wide(text, a, start) == expected_one, tprint("find wide in % from %", text, start));
            check(find_two_narrow(text, a, b, start) == expected_two, tprint("find_any narrow in % from %", text, start));
            check(!wide_ok || find_two_wide(text, a, b, start) == expected_two, tprint("find_any wide in % from %", text, start));
            check(find_three_narrow(text, a, b, c, start) == expected_three, tprint("find_any3 narrow in % from %", text, start));
            check(!wide_ok || find_three_wide(text, a, b, c, start) == expected_three, tprint("find_any3 wide in % from %", text, start));

            end := start;
            last_one := naive_find_last_any(text, .[a], end);
            last_two := naive_find_last_any(text, .[a, b], end);
            last_three := naive_find_last_any(text, .[a, b, c], end);

            check(find_last_byte_narrow(text, a, end) == last_one, tprint("find_last narrow in % from %", text, start));
            check(!wide_ok || find_last_byte_wide(text, a, end) == last_one, tprint("find_last wide in % from %", text, start));
            check(find_last_two_narrow(text, a, b, end) == last_two, tprint("find_last_any narrow in % from %", text, start));
            check(!wide_ok || find_last_two_wide(text, a, b, end) == last_two, tprint("find_last_any wide in % from %", text, start));
            check(find_last_three_narrow(text, a, b, c, end) == last_three, tprint("find_last_any3 narrow in % from %", text, start));
            check(!wide_ok || find_last_three_wide(text, a, b, c, end) == last_three, tprint("find_last_any3 wide in % from %", text, start));

            other := naive_find_other(text, a, start);
            last_other := naive_find_last_other(text, a, end);

            check(find_other_byte_narrow(text, a, start) == other, tprint("find_not narrow in % from %", text, start));
            check(!wide_ok || find_other_byte_wide(text, a, start) == other, tprint("find_not wide in % from %", text, start));
            check(find_last_other_byte_narrow(text, a, end) == last_other, tprint("find_last_not narrow in % from %", text, start));
            check(!wide_ok || find_last_other_byte_wide(text, a, end) == last_other, tprint("find_last_not wide in % from %", text, start));
        }

        expected := naive_count(text, a);

        check(count_byte_narrow(text, a) == expected, tprint("count narrow in %", text));
        check(!wide_ok || count_byte_wide(text, a) == expected, tprint("count wide in %", text));
    }
}

// Random bytes, half of them from a small pool so that matches are common; the pool reaches both
// halves of the byte range.
set_bytes :: (count: int, pool: [] u8) -> [] u8 {
    bytes := NewArray(count, u8,, temp);

    for *bytes {
        roll := random_get();
        it.* = ifx roll % 2 then pool[(roll >> 8) % cast(u64) pool.count] else cast,trunc(u8) (roll >> 16);
    }

    return bytes;
}

// The plain loop's answer for every start, from one pass backwards: at each position, the first one
// at or after it where each set has the byte at its gap, or -1.
first_matches :: (text: string, sets: [] *Byte_Set, gaps: [] int, wanted := true) -> [] int {
    firsts := NewArray(text.count + 2, int,, temp);
    next := -1;
    i := firsts.count - 1;

    while i >= 0 {
        if i < text.count - gaps[gaps.count - 1] {
            hit := true;
            for sets if contains(it, text[i + gaps[it_index]]) != wanted hit = false;
            if hit next = i;
        }

        firsts[i] = next;
        i -= 1;
    }

    return firsts;
}

// The same for the last one before every end.
last_matches :: (text: string, set: *Byte_Set, wanted: bool) -> [] int {
    lasts := NewArray(text.count + 2, int,, temp);
    last := -1;

    for 0..text.count {
        lasts[it] = last;
        if it < text.count && contains(set, text[it]) == wanted last = it;
    }

    lasts[text.count + 1] = last; // past the end: the whole text

    return lasts;
}

// The three versions of each search over sets, and the public procedures, against the plain loop
// over the same random input.
sets :: () {
    avx2 := CPU != .X64 || cpu_features().avx2;
    sse42 := CPU != .X64 || cpu_features().sse42;

    for round: 0..199 {
        pool := set_bytes(1 + cast(int) (random_get() % 24), .[0]);
        // Few members, or enough high nibbles for the two-table form.
        members := ifx round % 4 == 0 then set_bytes(12 + cast(int) (random_get() % 40), pool) else set_bytes(1 + cast(int) (random_get() % 6), pool);
        first := make_byte_set(members);
        second := make_byte_set(set_bytes(1 + cast(int) (random_get() % 5), pool));
        third := make_byte_set(set_bytes(2 + cast(int) (random_get() % 5), pool));
        size := round * 2 + cast(int) (random_get() % 2); // every length up to 400, in steps of two
        text := cast(string) set_bytes(size, pool);
        gap := 1 + cast(int) (random_get() % 3);
        gap_3 := gap + 1 + cast(int) (random_get() % 3);

        ones := first_matches(text, .[*first], .[0]);
        twos := first_matches(text, .[*first, *second], .[0, gap]);
        threes := first_matches(text, .[*first, *second, *third], .[0, gap, gap_3]);
        others := first_matches(text, .[*first], .[0], false);
        lasts := last_matches(text, *first, true);
        last_others := last_matches(text, *first, false);
        outside := complement(*first);
        start := 0;

        for 0..255 check(contains(*outside, cast(u8) it) != contains(*first, cast(u8) it), tprint("complement round %, byte %", round, it));

        check(find_last(*first, text) == lasts[size], tprint("set find_last round %, % bytes", round, size));
        check(find_last_not(*first, text) == last_others[size], tprint("set find_last_not round %, % bytes", round, size));

        while start <= size + 1 {
            // The public procedures pick one of the versions below, so the one-by-one starts do for them.
            public := start < 32;
            one := ones[start];

            if public check(find(*first, text, start) == one, tprint("set find round %, % bytes from %", round, size, start));

            if public {
                check(find_any(text, members, start) == one, tprint("find_any round %, % bytes from %", round, size, start));
                check(find_last_any(text, members, start) == lasts[start], tprint("find_last_any round %, % bytes to %", round, size, start));
                check(find_not_any(text, members, start) == others[start], tprint("find_not_any round %, % bytes from %", round, size, start));
                check(find_last_not_any(text, members, start) == last_others[start], tprint("find_last_not_any round %, % bytes to %", round, size, start));
                check(find_not(*first, text, start) == others[start], tprint("set find_not round %, % bytes from %", round, size, start));
                check(find_last_not(*first, text, start) == last_others[start], tprint("set find_last_not round %, % bytes to %", round, size, start));
            }

            // The whole membership table answers for every set.
            check(find_wide_baseline(*first, text, start) == one, tprint("wide baseline round %, % bytes from %", round, size, start));
            check(!sse42 || find_wide_sse42(*first, text, start) == one, tprint("wide sse42 round %, % bytes from %", round, size, start));
            check(!avx2 || find_wide_avx2(*first, text, start) == one, tprint("wide avx2 round %, % bytes from %", round, size, start));
            check(find_last_wide_baseline(*first, text, start) == lasts[start], tprint("last wide baseline round %, % bytes to %", round, size, start));
            check(!sse42 || find_last_wide_sse42(*first, text, start) == lasts[start], tprint("last wide sse42 round %, % bytes to %", round, size, start));
            check(!avx2 || find_last_wide_avx2(*first, text, start) == lasts[start], tprint("last wide avx2 round %, % bytes to %", round, size, start));

            if !first.wide {
                check(find_in_set_baseline(*first, text, start) == one, tprint("set baseline round %, % bytes from %", round, size, start));
                check(!sse42 || find_in_set_sse42(*first, text, start) == one, tprint("set sse42 round %, % bytes from %", round, size, start));
                check(!avx2 || find_in_set_avx2(*first, text, start) == one, tprint("set avx2 round %, % bytes from %", round, size, start));
            }

            two := twos[start];

            if public check(find_pair(*first, *second, gap, text, start) == two, tprint("pair round %, % bytes from %", round, size, start));

            three := threes[start];

            if public check(find_triple(*first, *second, *third, gap, gap_3, text, start) == three, tprint("triple round %, % bytes from %", round, size, start));

            if !first.wide {
                bounded := text;
                bounded.count = max(size - gap, 0);
                check(pair_search_baseline(bounded, *first, *second, gap, start) == two, tprint("pair baseline round %, % bytes from %", round, size, start));
                check(!sse42 || pair_search_sse42(bounded, *first, *second, gap, start) == two, tprint("pair sse42 round %, % bytes from %", round, size, start));
                check(!avx2 || pair_search_avx2(bounded, *first, *second, gap, start) == two, tprint("pair avx2 round %, % bytes from %", round, size, start));

                bounded.count = max(size - gap_3, 0);
                check(triple_search_baseline(bounded, *first, *second, *third, gap, gap_3, start) == three, tprint("triple baseline round %, % bytes from %", round, size, start));
                check(!sse42 || triple_search_sse42(bounded, *first, *second, *third, gap, gap_3, start) == three, tprint("triple sse42 round %, % bytes from %", round, size, start));
                check(!avx2 || triple_search_avx2(bounded, *first, *second, *third, gap, gap_3, start) == three, tprint("triple avx2 round %, % bytes from %", round, size, start));
            }

            // Every alignment in a 32-byte chunk one by one, then steps that fall on all of them again.
            start += ifx start < 32 then 1 else 29;
        }

        reset_temporary_storage();
    }
}

// A run of more than 255 chunks of the same byte fills the u8 counters of the count kernels.
long_runs :: () {
    for size: s64.[255 * 32 + 5, 255 * 16 * 3, 70_000] {
        text := alloc_string(size,, temp);

        memset(text.data, #char "x", size);
        check(count_byte_narrow(text, #char "x") == size, "count narrow of a long run");
        check(!wide_ok || count_byte_wide(text, #char "x") == size, "count wide of a long run");
        check(!wide_ok || count_byte_wide(text, #char "y") == 0, "count wide, no match");
    }
}

substrings :: () {
    for round: 0..40 {
        alphabet := ifx round % 2 == 0 then "ab" else "abcdefghijklmnop";
        size := cast(int) (random_get() % 500);
        text := random_text(size, alphabet);

        for 0..30 {
            length := 2 + cast(int) (random_get() % 8);
            needle: string;

            if size >= length && random_get() % 2 == 0 {
                at := cast(int) (random_get() % cast(u64) (size - length + 1));
                needle = string.{ length, text.data + at };
            } else {
                needle = random_text(length, alphabet);
            }

            finder := make_finder(needle);

            for start: s64.[-1, 0, 1, 7, 33, size / 2, size - 1, size, size + 1] {
                expected := naive_find(text, needle, start);

                check(find_finder_narrow(*finder, text, start) == expected, tprint("find narrow % in % from %", needle, text, start));
                check(!wide_ok || find_finder_wide(*finder, text, start) == expected, tprint("find wide % in % from %", needle, text, start));

                expected_last := naive_find_last(text, needle, start);

                check(find_last_finder_narrow(*finder, text, start) == expected_last, tprint("find_last narrow % in % from %", needle, text, start));
                check(!wide_ok || find_last_finder_wide(*finder, text, start) == expected_last, tprint("find_last wide % in % from %", needle, text, start));
            }
        }
    }
}

main :: () {
    wide_ok = CPU != .X64 || cpu_features().avx2;
    if !wide_ok print("no AVX2 here: the 32-byte versions are not run\n");

    random_seed(20261022);
    bytes();
    long_runs();
    substrings();
    sets();

    if failures {
        print("% failures\n", failures);
        exit(1);
    }
}

//= exit 0
