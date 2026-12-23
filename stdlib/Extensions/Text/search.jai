// Fast searches for bytes and substrings, with vector instructions.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// text := "id,name;note\nneedle in a/haystack";
// at := Text.find(text, #char "\n"); // the first newline, or -1
// at = Text.find_any(text, .[#char ",", #char ";"]);
// at = Text.find(text, "needle"); // the first "needle", or -1
// at = Text.find_last(text, #char "/");
//
// // A needle searched for many times: its analysis is done once.
// finder := Text.make_finder("needle");
// at = Text.find(*finder, text, start = at + 1);
// ```
//
// Every search takes `start` and returns a position in the whole text, or -1. Every search is
// linear in the text, including substring search with a needle built to defeat it.

// The first `byte` at or after `start`, or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find("a,b,c", #char ",") == 1);
// assert(Text.find("a,b,c", #char ",", 2) == 3);
// assert(Text.find("abc", #char ",") == -1);
// ```
find :: inline (text: string, byte: u8, start := 0) -> int {
    return find_byte(text, byte, start);
}

// The first of any of `bytes` at or after `start`, or -1. Up to three bytes use dedicated
// vector searches; more build a [Byte_Set] for this call, so build one yourself to search
// for the same bytes many times.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find_any("key=value;", .[#char ";", #char "="]) == 3);
// assert(Text.find_any("a|b,c", .[#char ",", #char "|", #char ";"], 2) == 3);
// assert(Text.find_any("abc", .[]) == -1);
// ```
find_any :: inline (text: string, bytes: [] u8, start := 0) -> int {
    if bytes.count == {
        case 0; return -1;
        case 1; return find_byte(text, bytes[0], start);
        case 2; return find_two(text, bytes[0], bytes[1], start);
        case 3; return find_three(text, bytes[0], bytes[1], bytes[2], start);
    }

    set := make_byte_set(bytes);

    return find(*set, text, start);
}

// The last `byte` before `end` (-1: the end of the text), or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find_last("a/b/c", #char "/") == 3);
// assert(Text.find_last("a/b/c", #char "/", 3) == 1);
// ```
find_last :: inline (text: string, byte: u8, end := -1) -> int {
    return find_last_byte(text, byte, end);
}

// The last of any of `bytes` before `end` (-1: the end of the text), or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find_last_any("dir\\file/name", .[#char "/", #char "\\"]) == 8);
// assert(Text.find_last_any("a;b,c|d", .[#char ";", #char ",", #char "|", #char "!"], 5) == 3);
// ```
find_last_any :: inline (text: string, bytes: [] u8, end := -1) -> int {
    if bytes.count == {
        case 0; return -1;
        case 1; return find_last_byte(text, bytes[0], end);
        case 2; return find_last_two(text, bytes[0], bytes[1], end);
        case 3; return find_last_three(text, bytes[0], bytes[1], bytes[2], end);
    }

    set: Byte_Set;
    for bytes set.bits[it >> 3] |= cast(u8) (1 << (it & 7));

    i := ifx end < 0 || end > text.count then text.count else end;
    while i > 0 {
        i -= 1;
        if contains(*set, text[i]) return i;
    }

    return -1;
}

// How many times `byte` occurs in the text.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.count("a\nb\nc", #char "\n") == 2);
// ```
count :: inline (text: string, byte: u8) -> int {
    return count_byte(text, byte);
}

// A set of bytes to search for, any number of them. Make it once with [make_byte_set].
Byte_Set :: struct {
    low: [2] u8x16; // per low nibble: the buckets holding a byte with that low nibble
    high: [2] u8x16; // per high nibble: its bucket bit
    wide: bool; // the bytes have more than 8 high nibbles, so both table pairs are used
    single: s16 = -1; // the set's only byte, or -1: then a plain compare finds it
    bits: [32] u8; // membership, one bit per byte
}

// Builds the [Byte_Set] holding `bytes`. Reuse it across searches.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// delimiters := Text.make_byte_set(.[#char " ", #char "\t", #char ",", #char ";"]);
// assert(Text.find(*delimiters, "one;two three") == 3);
// ```
make_byte_set :: (bytes: [] u8) -> Byte_Set {
    set: Byte_Set;
    for bytes set.bits[it >> 3] |= cast(u8) (1 << (it & 7));

    // Each high nibble in the set gets one of 8 bucket bits; a byte is in the set when the
    // bucket of its high nibble is among those listed for its low nibble.
    bucket: [16] int;
    used := 0;

    for h: 0..15 {
        bucket[h] = -1;

        for l: 0..15 {
            b := h * 16 + l;
            if set.bits[b >> 3] & (1 << (b & 7)) {
                bucket[h] = used;
                used += 1;
                break;
            }
        }
    }

    set.wide = used > 8;
    members := 0;

    for b: 0..255 if set.bits[b >> 3] & (1 << (b & 7)) {
        members += 1;
        set.single = cast(s16) b;
    }

    if members != 1 set.single = -1;

    for h: 0..15 {
        k := bucket[h];
        if k < 0 continue;

        pair := k / 8;
        bit := cast(u8) (1 << (k % 8));

        set.high[pair].lanes[h] = bit;

        for l: 0..15 {
            b := h * 16 + l;
            if set.bits[b >> 3] & (1 << (b & 7)) set.low[pair].lanes[l] |= bit;
        }
    }

    return set;
}

// Whether `byte` is in the set.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// vowels := Text.make_byte_set(.[#char "a", #char "e", #char "i", #char "o", #char "u"]);
// assert(Text.contains(*vowels, #char "e"));
// assert(!Text.contains(*vowels, #char "z"));
// ```
contains :: inline (set: *Byte_Set, byte: u8) -> bool {
    return (set.bits[byte >> 3] & (1 << (byte & 7))) != 0;
}

// The first byte of the set at or after `start`, or -1.
find :: (set: *Byte_Set, text: string, start := 0) -> int {
    if set.wide return find_wide(set, text, start);

    return find_in_set(set, text, start);
}

// The first i at or after `start` where text[i] is in `first` and text[i + gap] is in `second`,
// or -1. Two rare-ish bytes at a fixed distance pick out far fewer places than either alone.
find_pair :: (first: *Byte_Set, second: *Byte_Set, gap: int, text: string, start := 0) -> int {
    if first.wide || second.wide {
        i := max(start, 0);
        while i < text.count - gap {
            if contains(first, text[i]) && contains(second, text[i + gap]) return i;
            i += 1;
        }

        return -1;
    }

    // Searching the first text.count - gap positions keeps every read of text[i + gap] inside.
    bounded := text;
    bounded.count -= gap;
    if first.single >= 0 && second.single >= 0 return pair_bytes_search(bounded, cast(u8) first.single, cast(u8) second.single, gap, start);

    return pair_search(bounded, first, second, gap, start);
}

// The same with three sets: text[i] in `first`, text[i + gap_2] in `second`, text[i + gap_3] in
// `third`, with gap_3 the largest gap.
find_triple :: (first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, text: string, start := 0) -> int {
    if first.wide || second.wide || third.wide {
        i := max(start, 0);
        while i < text.count - gap_3 {
            if contains(first, text[i]) && contains(second, text[i + gap_2]) && contains(third, text[i + gap_3]) return i;
            i += 1;
        }

        return -1;
    }

    bounded := text;
    bounded.count -= gap_3;
    if first.single >= 0 && second.single >= 0 && third.single >= 0 return triple_bytes_search(bounded, cast(u8) first.single, cast(u8) second.single, cast(u8) third.single, gap_2, gap_3, start);

    return triple_search(bounded, first, second, third, gap_2, gap_3, start);
}

// The first `needle` at or after `start`, or -1. An empty needle is found at `start`.
// Searching one needle many times is faster with a [Finder].
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find("one two one", "one", 1) == 8);
// assert(Text.find("one two", "three") == -1);
// ```
find :: (text: string, needle: string, start := 0) -> int {
    if needle.count == 1 return find(text, needle[0], start);
    finder := make_finder(needle);
    return find(*finder, text, start);
}

// The last `needle` ending at or before `end` (-1: the end of the text), or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find_last("one two one", "one") == 8);
// ```
find_last :: (text: string, needle: string, end := -1) -> int {
    if needle.count == 1 return find_last(text, needle[0], end);
    finder := make_finder(needle);
    return find_last(*finder, text, end);
}

// A needle prepared for repeated searches. It points into the needle, which must outlive it.
Finder :: struct {
    needle: string;
    // The two bytes the vector loop looks for, at these positions in the needle: the rarest two
    // in typical text, so that few candidates need checking.
    first_offset, second_offset: int;
    first_byte, second_byte: u8;
    // Two-Way's factorization, for the linear-time path.
    critical: int;
    period: int;
    periodic: bool;
    // The same for the needle read backwards, for find_last.
    reverse_critical: int;
    reverse_period: int;
    reverse_periodic: bool;
}

// Analyses `needle` once so that [find] and [find_last] on the [Finder] skip that work.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// finder := Text.make_finder("ab");
// at := Text.find(*finder, "xxabxxab");
// assert(at == 2);
// assert(Text.find(*finder, "xxabxxab", at + 1) == 6);
// ```
make_finder :: (needle: string) -> Finder {
    finder: Finder;
    finder.needle = needle;
    if needle.count == 0 return finder;

    // The rarest byte, then the rarest at a different position.
    first := 0;
    for 1..needle.count - 1 if rarity(needle[it]) < rarity(needle[first]) first = it;

    second := -1;

    for 0..needle.count - 1 {
        if it == first continue;
        if second < 0 || rarity(needle[it]) < rarity(needle[second]) second = it;
    }

    if second < 0 second = first;

    finder.first_offset = min(first, second);
    finder.second_offset = max(first, second);
    finder.first_byte = needle[finder.first_offset];
    finder.second_byte = needle[finder.second_offset];

    finder.critical, finder.period, finder.periodic = factorize(needle, false);
    finder.reverse_critical, finder.reverse_period, finder.reverse_periodic = factorize(needle, true);

    return finder;
}

// The first match at or after `start`, or -1.
find :: inline (finder: *Finder, text: string, start := 0) -> int {
    return find_finder(finder, text, start);
}

// The last match ending at or before `end` (-1: the end of the text), or -1.
find_last :: inline (finder: *Finder, text: string, end := -1) -> int {
    return find_last_finder(finder, text, end);
}

#scope_module

find_finder_body :: inline ($V: Type, finder: *Finder, text: string, start := 0) -> int {
    Bytes :: V;
    LANES :: V.N;
    needle := finder.needle;

    if start < 0 start = 0;
    if needle.count == 0 return ifx start <= text.count then start else -1;
    if start + needle.count > text.count return -1;
    if needle.count == 1 return find(text, needle[0], start);

    last_start := text.count - needle.count; // the last place a match can begin
    i := start;

    if last_start - i + 1 >= LANES {
        first := splat(Bytes, finder.first_byte);
        second := splat(Bytes, finder.second_byte);
        // Candidates that turned out wrong. While they stay rare compared with the bytes
        // scanned, the vector loop wins; once they don't, the needle and text are the kind that
        // defeat it, and Two-Way takes over to stay linear.
        misses := 0;
        one := text.data + finder.first_offset;
        two := text.data + finder.second_offset;

        while i + LANES - 1 <= last_start {
            // Four chunks of candidates per branch while none of them fit.
            if i + 4 * LANES - 1 <= last_start {
                m0 := eq(load(Bytes, one + i), first) & eq(load(Bytes, two + i), second);
                m1 := eq(load(Bytes, one + i + LANES), first) & eq(load(Bytes, two + i + LANES), second);
                m2 := eq(load(Bytes, one + i + 2 * LANES), first) & eq(load(Bytes, two + i + 2 * LANES), second);
                m3 := eq(load(Bytes, one + i + 3 * LANES), first) & eq(load(Bytes, two + i + 3 * LANES), second);

                if !any(m0 | m1 | m2 | m3) {
                    i += 4 * LANES;
                    continue;
                }
            }

            bits := to_bits(eq(load(Bytes, one + i), first) & eq(load(Bytes, two + i), second));
            while bits {
                candidate := i + trailing_zeros(bits);
                if memcmp(text.data + candidate, needle.data, needle.count) == 0 return candidate;
                misses += 1;
                bits &= bits - 1;
            }

            i += LANES;
            if misses > 8 && misses * 32 > i - start return two_way_forward(finder, text, i);
        }
    }

    return two_way_forward(finder, text, i);
}

find_last_finder_body :: inline ($V: Type, finder: *Finder, text: string, end := -1) -> int {
    Bytes :: V;
    LANES :: V.N;
    needle := finder.needle;

    if end < 0 || end > text.count end = text.count;
    if needle.count == 0 return end;
    if needle.count > end return -1;
    if needle.count == 1 return find_last(text, needle[0], end);

    // i is one past the last place a match may begin.
    i := end - needle.count + 1;
    if i >= LANES {
        first := splat(Bytes, finder.first_byte);
        second := splat(Bytes, finder.second_byte);
        misses := 0;

        while i >= LANES {
            base := i - LANES;
            a := load(Bytes, text.data + base + finder.first_offset);
            b := load(Bytes, text.data + base + finder.second_offset);
            bits := to_bits(eq(a, first) & eq(b, second));

            while bits {
                top := 63 - leading_zeros(bits);
                candidate := base + top;

                if memcmp(text.data + candidate, needle.data, needle.count) == 0 return candidate;

                misses += 1;
                bits &= ~((cast(u64) 1) << top);
            }

            i = base;
            if misses > 8 && misses * 32 > end - i return two_way_backward(finder, text, i + needle.count - 2);
        }
    }

    return two_way_backward(finder, text, i + needle.count - 2);
}

#scope_module

#insert #run wrappers("find_finder", "finder: *Finder, text: string, start := 0", "finder, text, start", "int", "text.count - max(start, 0) < 64");
#insert #run wrappers("find_last_finder", "finder: *Finder, text: string, end := -1", "finder, text, end", "int", "(ifx end < 0 || end > text.count then text.count else end) < 64");

// The searches that compare bytes exist twice: 16 bytes at a time for every processor, and 32 at a
// time compiled for AVX2. The first call of each picks one (pick_target) and keeps it in a table, so
// no call checks the processor.
#insert #run dispatch("find_byte", "text: string, byte: u8, start := 0", "text, byte, start", "int", "a := byte;", forward_search("eq(chunk, a)", "c == a"), "text.count - max(start, 0) < 64");
#insert #run dispatch("find_two", "text: string, a: u8, b: u8, start := 0", "text, a, b, start", "int", "", forward_search("eq(chunk, a) | eq(chunk, b)", "c == a || c == b"), "text.count - max(start, 0) < 64");
#insert #run dispatch("find_three", "text: string, a: u8, b: u8, c: u8, start := 0", "text, a, b, c, start", "int", "third := c;", forward_search("eq(chunk, a) | eq(chunk, b) | eq(chunk, third)", "c == a || c == b || c == third"), "text.count - max(start, 0) < 64");
#insert #run dispatch("find_last_byte", "text: string, byte: u8, end := -1", "text, byte, end", "int", "a := byte;", backward_search("eq(chunk, a)", "c == a"), "(ifx end < 0 || end > text.count then text.count else end) < 64");
#insert #run dispatch("find_last_two", "text: string, a: u8, b: u8, end := -1", "text, a, b, end", "int", "", backward_search("eq(chunk, a) | eq(chunk, b)", "c == a || c == b"), "(ifx end < 0 || end > text.count then text.count else end) < 64");
#insert #run dispatch("find_last_three", "text: string, a: u8, b: u8, c: u8, end := -1", "text, a, b, c, end", "int", "third := c;", backward_search("eq(chunk, a) | eq(chunk, b) | eq(chunk, third)", "c == a || c == b || c == third"), "(ifx end < 0 || end > text.count then text.count else end) < 64");
#insert #run dispatch("count_byte", "text: string, byte: u8", "text, byte", "int", "", count_loop(), "text.count < 64");

// The searches for sets look bytes up in tables, which the x86 baseline has no instruction for, so
// they come in three versions: SSE4.2, AVX2, and the baseline's, which on x86 tests one bit per
// byte instead. Elsewhere the baseline has the instruction. They are written out, not generated like
// the searches above: `String` imports this module, so what runs at compile time here runs in most
// programs.
find_in_set_body :: inline ($V: Type, set: *Byte_Set, text: string, start: int) -> int {
    Bytes :: V;
    LANES :: V.N;
    low, high := set.low[0], set.high[0];
    #insert #run forward_search("in_set(chunk, low, high)", "contains(set, c)");
}

find_in_set_baseline :: no_inline (set: *Byte_Set, text: string, start: int) -> int {
    #if X86 {
        i := max(start, 0);

        while i < text.count {
            c := text[i];
            if contains(set, c) return i;
            i += 1;
        }

        return -1;
    } else {
        return find_in_set_body(u8x16, set, text, start);
    }
}

find_in_set_sse42 :: no_inline (set: *Byte_Set, text: string, start: int) -> int #target_features "sse4.2" {
    return find_in_set_body(u8x16, set, text, start);
}

find_in_set_avx2 :: no_inline (set: *Byte_Set, text: string, start: int) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return find_in_set_sse42(set, text, start);
    return find_in_set_body(u8x32, set, text, start);
}

find_in_set_table: type_of(find_in_set_baseline) = find_in_set_first;

find_in_set_first :: (set: *Byte_Set, text: string, start: int) -> int {
    find_in_set_table = pick_target(find_in_set_baseline, sse42 = find_in_set_sse42, avx2 = find_in_set_avx2);
    return find_in_set_table(set, text, start);
}

find_in_set :: (set: *Byte_Set, text: string, start: int) -> int {
    return find_in_set_table(set, text, start);
}

pair_search_body :: inline ($V: Type, text: string, first: *Byte_Set, second: *Byte_Set, gap: int, start: int) -> int {
    Bytes :: V;
    LANES :: V.N;
    low_a, high_a := first.low[0], first.high[0];
    low_b, high_b := second.low[0], second.high[0];

    #insert #run forward_search("in_set(chunk, low_a, high_a) & in_set(load(Bytes, at + gap), low_b, high_b)", "contains(first, c) && contains(second, text.data[i + gap])");
}

pair_search_baseline :: no_inline (text: string, first: *Byte_Set, second: *Byte_Set, gap: int, start: int) -> int {
    #if X86 {
        i := max(start, 0);

        while i < text.count {
            c := text[i];
            if contains(first, c) && contains(second, text.data[i + gap]) return i;
            i += 1;
        }

        return -1;
    } else {
        return pair_search_body(u8x16, text, first, second, gap, start);
    }
}

pair_search_sse42 :: no_inline (text: string, first: *Byte_Set, second: *Byte_Set, gap: int, start: int) -> int #target_features "sse4.2" {
    return pair_search_body(u8x16, text, first, second, gap, start);
}

pair_search_avx2 :: no_inline (text: string, first: *Byte_Set, second: *Byte_Set, gap: int, start: int) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return pair_search_sse42(text, first, second, gap, start);
    return pair_search_body(u8x32, text, first, second, gap, start);
}

pair_search_table: type_of(pair_search_baseline) = pair_search_first;

pair_search_first :: (text: string, first: *Byte_Set, second: *Byte_Set, gap: int, start: int) -> int {
    pair_search_table = pick_target(pair_search_baseline, sse42 = pair_search_sse42, avx2 = pair_search_avx2);
    return pair_search_table(text, first, second, gap, start);
}

pair_search :: (text: string, first: *Byte_Set, second: *Byte_Set, gap: int, start: int) -> int {
    return pair_search_table(text, first, second, gap, start);
}

triple_search_body :: inline ($V: Type, text: string, first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, start: int) -> int {
    Bytes :: V;
    LANES :: V.N;
    low_a, high_a := first.low[0], first.high[0];
    low_b, high_b := second.low[0], second.high[0];
    low_c, high_c := third.low[0], third.high[0];

    #insert #run forward_search("in_set(chunk, low_a, high_a) & in_set(load(Bytes, at + gap_2), low_b, high_b) & in_set(load(Bytes, at + gap_3), low_c, high_c)", "contains(first, c) && contains(second, text.data[i + gap_2]) && contains(third, text.data[i + gap_3])");
}

triple_search_baseline :: no_inline (text: string, first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, start: int) -> int {
    #if X86 {
        i := max(start, 0);

        while i < text.count {
            c := text[i];
            if contains(first, c) && contains(second, text.data[i + gap_2]) && contains(third, text.data[i + gap_3]) return i;
            i += 1;
        }

        return -1;
    } else {
        return triple_search_body(u8x16, text, first, second, third, gap_2, gap_3, start);
    }
}

triple_search_sse42 :: no_inline (text: string, first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, start: int) -> int #target_features "sse4.2" {
    return triple_search_body(u8x16, text, first, second, third, gap_2, gap_3, start);
}

triple_search_avx2 :: no_inline (text: string, first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, start: int) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return triple_search_sse42(text, first, second, third, gap_2, gap_3, start);
    return triple_search_body(u8x32, text, first, second, third, gap_2, gap_3, start);
}

triple_search_table: type_of(triple_search_baseline) = triple_search_first;

triple_search_first :: (text: string, first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, start: int) -> int {
    triple_search_table = pick_target(triple_search_baseline, sse42 = triple_search_sse42, avx2 = triple_search_avx2);
    return triple_search_table(text, first, second, third, gap_2, gap_3, start);
}

triple_search :: (text: string, first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, start: int) -> int {
    return triple_search_table(text, first, second, third, gap_2, gap_3, start);
}

find_wide_body :: inline ($V: Type, set: *Byte_Set, text: string, start: int) -> int {
    Bytes :: V;
    LANES :: V.N;
    low0, low1 := set.low[0], set.low[1];
    high0, high1 := set.high[0], set.high[1];

    #insert #run forward_search("ne((lookup(low0, chunk & 15) & lookup(high0, chunk >> 4)) | (lookup(low1, chunk & 15) & lookup(high1, chunk >> 4)), 0)", "contains(set, c)");
}

find_wide_baseline :: no_inline (set: *Byte_Set, text: string, start: int) -> int {
    #if X86 {
        i := max(start, 0);

        while i < text.count {
            c := text[i];
            if contains(set, c) return i;
            i += 1;
        }

        return -1;
    } else {
        return find_wide_body(u8x16, set, text, start);
    }
}

find_wide_sse42 :: no_inline (set: *Byte_Set, text: string, start: int) -> int #target_features "sse4.2" {
    return find_wide_body(u8x16, set, text, start);
}

find_wide_avx2 :: no_inline (set: *Byte_Set, text: string, start: int) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return find_wide_sse42(set, text, start);
    return find_wide_body(u8x32, set, text, start);
}

find_wide_table: type_of(find_wide_baseline) = find_wide_first;

find_wide_first :: (set: *Byte_Set, text: string, start: int) -> int {
    find_wide_table = pick_target(find_wide_baseline, sse42 = find_wide_sse42, avx2 = find_wide_avx2);
    return find_wide_table(set, text, start);
}

find_wide :: (set: *Byte_Set, text: string, start: int) -> int {
    return find_wide_table(set, text, start);
}

in_set :: inline (chunk: Vector(u8, $N), low: u8x16, high: u8x16) -> Mask(u8, N) {
    return ne(lookup(low, chunk & 15) & lookup(high, chunk >> 4), 0);
}

// The same searches for sets of one byte each: a compare instead of two table lookups.
pair_bytes_search :: no_inline (text: string, a: u8, b: u8, gap: int, start: int) -> int {
    #insert #run forward_search("eq(chunk, a) & eq(load(Bytes, at + gap), b)", "c == a && text.data[i + gap] == b");
}

triple_bytes_search :: no_inline (text: string, a: u8, b: u8, c3: u8, gap_2: int, gap_3: int, start: int) -> int {
    #insert #run forward_search("eq(chunk, a) & eq(load(Bytes, at + gap_2), b) & eq(load(Bytes, at + gap_3), c3)", "c == a && text.data[i + gap_2] == b && text.data[i + gap_3] == c3");
}

#import "Basic";
#import "Extensions/SIMD";

Bytes :: u8x16;
LANES :: 16;

X86 :: CPU == .X64 || ARCHITECTURE == .X86;

// The chunked loop shared by the forward byte searches: `test` makes a Mask from `chunk` (which
// was loaded from `at`), and `scalar` tests one byte `c` (text[i]). The last partial chunk is read again overlapping the one before.
forward_search :: (test: string, scalar: string) -> string {
    return tprint(#string JAI
    i := max(start, 0);
    if text.count - i >= LANES {
        // Four chunks at a time, combined, so the loop branches once per 64 bytes.
        while i + 4 * LANES <= text.count {
            at := text.data + i;
            chunk := load(Bytes, at);
            m0 := %1;
            at += LANES;
            chunk = load(Bytes, at);
            m1 := %1;
            at += LANES;
            chunk = load(Bytes, at);
            m2 := %1;
            at += LANES;
            chunk = load(Bytes, at);
            m3 := %1;
            if any(m0 | m1 | m2 | m3) {
                // Which chunk holds the hit is unpredictable, so pick it without branches.
                found := 3 * LANES + first_true(m3);
                found = ifx any(m2) then 2 * LANES + first_true(m2) else found;
                found = ifx any(m1) then LANES + first_true(m1) else found;
                found = ifx any(m0) then first_true(m0) else found;
                return i + found;
            }
            i += 4 * LANES;
        }
        while i + LANES <= text.count {
            at := text.data + i;
            chunk := load(Bytes, at);
            m := %1;
            if any(m) return i + first_true(m);
            i += LANES;
        }
        if i < text.count {
            last := text.count - LANES;
            at := text.data + last;
            chunk := load(Bytes, at);
            m := %1;
            // Lanes before i were already checked.
            bits := to_bits(m) >> (i - last);
            if bits return i + trailing_zeros(bits);
        }
        return -1;
    }
    while i < text.count {
        c := text[i];
        if %2 return i;
        i += 1;
    }
    return -1;
JAI, test, scalar);
}

// The backward byte searches: the same loop from `end` down.
backward_search :: (test: string, scalar: string) -> string {
    return tprint(#string JAI
    i := ifx end < 0 || end > text.count then text.count else end; // one past the next byte to check
    if i >= LANES {
        while i >= 4 * LANES {
            p := text.data + i - 4 * LANES;
            chunk := load(Bytes, p + 3 * LANES);
            m3 := %1;
            chunk = load(Bytes, p + 2 * LANES);
            m2 := %1;
            chunk = load(Bytes, p + LANES);
            m1 := %1;
            chunk = load(Bytes, p);
            m0 := %1;
            if any(m0 | m1 | m2 | m3) {
                found := last_true(m0);
                found = ifx any(m1) then LANES + last_true(m1) else found;
                found = ifx any(m2) then 2 * LANES + last_true(m2) else found;
                found = ifx any(m3) then 3 * LANES + last_true(m3) else found;
                return i - 4 * LANES + found;
            }
            i -= 4 * LANES;
        }
        while i >= LANES {
            chunk := load(Bytes, text.data + i - LANES);
            m := %1;
            if any(m) return i - LANES + last_true(m);
            i -= LANES;
        }
        if i > 0 {
            chunk := load(Bytes, text.data);
            m := %1;
            // Only lanes below i are left to check.
            bits := to_bits(m) & (((cast(u64) 1) << i) - 1);
            if bits return 63 - leading_zeros(bits);
        }
        return -1;
    }
    while i > 0 {
        i -= 1;
        c := text[i];
        if %2 return i;
    }
    return -1;
JAI, test, scalar);
}

sum_lanes :: (sums: Vector(u8, $N)) -> int {
    total := 0;
    for 0..N - 1 total += sums[it];
    return total;
}

// The source of a search `name` that takes `params` (called with `args`), in four procedures and
// a table: a body over any vector type, a 16-byte and a 32-byte (AVX2) version of it, and the
// public procedure, which goes through the table. `body` is the search itself, using `Bytes` and
// `LANES` for the chunk type and its width, after `setup`. The 32-byte version hands texts under
// two chunks to the 16-byte one, which has a better loop for them. `short` says when.
dispatch :: (name: string, params: string, args: string, result: string, setup: string, body: string, short: string) -> string {
    return tprint(#string JAI
%1_body :: inline ($V: Type, %2) -> %4 {
    Bytes :: V;
    LANES :: V.N;
    %5
    %6
}

%7
JAI, name, params, args, result, setup, body, wrappers(name, params, args, result, short));
}

// The part of dispatch that does not depend on the search: the two versions, the table and the
// public procedure, around a `<name>_body` written by hand.
wrappers :: (name: string, params: string, args: string, result: string, short: string) -> string {
    return tprint(#string JAI
%1_narrow :: no_inline (%2) -> %4 {
    return %1_body(u8x16, %3);
}

%1_wide :: no_inline (%2) -> %4 #target_features "avx2" {
    if %5 return %1_narrow(%3);
    return %1_body(u8x32, %3);
}

%1_table: type_of(%1_narrow) = %1_first;

%1_first :: (%2) -> %4 {
    %1_table = pick_target(%1_narrow, avx2 = %1_wide);
    return %1_table(%3);
}

%1 :: (%2) -> %4 {
    return %1_table(%3);
}
JAI, name, params, args, result, short);
}

count_loop :: () -> string {
    return #string JAI
    total := 0;
    i := 0;

    if text.count >= LANES {
        a := byte;

        // Matching lanes are 0xFF, which is -1 as a u8: subtracting the mask adds one per match.
        // A u8 lane holds up to 255 of them, so the sums are emptied every 255 chunks.
        while i + LANES <= text.count {
            sums := splat(Bytes, 0);
            rounds := min(255, (text.count - i) / LANES);

            for 1..rounds {
                chunk := load(Bytes, text.data + i);
                sums = sums - bitcast(Bytes, eq(chunk, a));
                i += LANES;
            }

            total += sum_lanes(sums);
        }
    }

    while i < text.count {
        if text[i] == byte total += 1;
        i += 1;
    }

    return total;
JAI;
}

// How common a byte is in typical text, data and code: lower is rarer. The vector loop looks for
// the needle's two rarest bytes, so a rough order is all that matters. Letters follow English
// frequencies, then come whitespace, digits, punctuation, and bytes outside ASCII.
rarity :: (byte: u8) -> u8 {
    return RARITY[byte];
}

RARITY_UTF8_LEAD :: 40;
RARITY_NUL :: 30;
RARITY_SYMBOL_LOW :: 50;
RARITY_SYMBOL_MID :: 45;
RARITY_SYMBOL_HIGH :: 40;
RARITY_SENTENCE_MARK :: 120;
RARITY_JOINER :: 90;
RARITY_PAREN :: 85;
RARITY_STATEMENT_MARK :: 80;
RARITY_DIGIT :: 110;
RARITY_ZERO :: 140;
RARITY_ONE :: 135;
RARITY_NEWLINE :: 150;
RARITY_TAB :: 110;
RARITY_CARRIAGE_RETURN :: 70;
RARITY_LOWER_BASE :: 250;
RARITY_LOWER_STEP :: 6;
RARITY_UPPER_BASE :: 130;
RARITY_UPPER_STEP :: 3;

RARITY :: #run make_rarity();

make_rarity :: () -> [256] u8 {
    table: [256] u8;
    // Control bytes other than whitespace, and bytes 0x80 and up, are rare in text; UTF-8 lead
    // bytes of common scripts less so than the rest.
    for 0..255 table[it] = 10;
    for 0xC2..0xF4 table[it] = RARITY_UTF8_LEAD;
    for 0x80..0xBF table[it] = 60;

    table[0] = RARITY_NUL;
    // Punctuation and symbols.
    for #char "!"..#char "/" table[it] = RARITY_SYMBOL_LOW;
    for #char ":"..#char "@" table[it] = RARITY_SYMBOL_LOW;
    for #char "["..#char "`" table[it] = RARITY_SYMBOL_MID;
    for #char "{"..#char "~" table[it] = RARITY_SYMBOL_HIGH;

    table[#char "."] = RARITY_SENTENCE_MARK;
    table[#char ","] = RARITY_SENTENCE_MARK;
    table[#char "_"] = RARITY_JOINER;
    table[#char "-"] = 100;
    table[#char "/"] = RARITY_JOINER;
    table[#char "\""] = RARITY_JOINER;
    table[#char "("] = RARITY_PAREN;
    table[#char ")"] = RARITY_PAREN;
    table[#char ";"] = RARITY_STATEMENT_MARK;
    table[#char "="] = RARITY_STATEMENT_MARK;
    // Digits, 0 and 1 most of all.
    for #char "0"..#char "9" table[it] = RARITY_DIGIT;

    table[#char "0"] = RARITY_ZERO;
    table[#char "1"] = RARITY_ONE;
    // Whitespace.
    table[#char " "] = 255;
    table[#char "\n"] = RARITY_NEWLINE;
    table[#char "\t"] = RARITY_TAB;
    table[#char "\r"] = RARITY_CARRIAGE_RETURN;
    // Letters, most common first; capitals are rarer than their lower case.
    ORDER :: "etaoinshrdlcumwfgypbvkjxqz";
    for ORDER {
        lower := it;
        table[lower] = cast(u8) (RARITY_LOWER_BASE - it_index * RARITY_LOWER_STEP);
        table[lower - 32] = cast(u8) (RARITY_UPPER_BASE - it_index * RARITY_UPPER_STEP);
    }

    return table;
}

// Two-Way (Crochemore and Perrin): exact search in linear time and constant space. The needle is
// split at a critical position into u and v; v is matched left to right, then u right to left.
// A mismatch in v skips past it; a mismatch in u skips by the period. For a needle that is
// not periodic, skipping by at least half the needle is safe, so there is no memory to keep.

// The critical position and period of the needle, or of the needle read backwards. `periodic`
// says whether u is a suffix of the start of v, which makes the period exact.
factorize :: (needle: string, backwards: bool) -> critical: int, period: int, periodic: bool {
    n := needle.count;

    at :: (i: int) -> u8 #expand {
        return ifx backwards then needle[n - 1 - i] else needle[i];
    }

    // The maximal suffix in one order and in the reverse order; the later one is critical.
    suffix_a, period_a := maximal_suffix(needle, backwards, false);
    suffix_b, period_b := maximal_suffix(needle, backwards, true);
    critical, period := suffix_a, period_a;

    if suffix_b > suffix_a then critical, period = suffix_b, period_b;

    // The needle has period `period` exactly when its first `critical` bytes repeat at
    // `period`; then a mismatch can carry its progress into the next try.
    periodic := critical + period <= n;
    if periodic {
        for 0..critical - 1 if at(it) != at(it + period) {
            periodic = false;
            break;
        }
    }

    if !periodic period = max(critical, n - critical) + 1;

    return critical, period, periodic;
}

// Where the lexicographically greatest suffix begins (or least, with `flip`), and its period.
maximal_suffix :: (needle: string, backwards: bool, flip: bool) -> start: int, period: int {
    n := needle.count;

    at :: (i: int) -> u8 #expand {
        return ifx backwards then needle[n - 1 - i] else needle[i];
    }

    best := 0; // the suffix found so far
    candidate := 1; // the suffix compared against it
    offset := 0; // how far they agree
    period := 1;

    while candidate + offset < n {
        x := at(candidate + offset);
        y := at(best + offset);
        greater := ifx flip then x < y else x > y;

        if x == y {
            if offset + 1 == period {
                candidate += period;
                offset = 0;
            } else {
                offset += 1;
            }
        } else if greater {
            // The candidate is the better suffix.
            best = candidate;
            candidate += 1;
            offset = 0;
            period = 1;
        } else {
            candidate += offset + 1;
            offset = 0;
            period = candidate - best;
        }
    }

    return best, period;
}

two_way_forward :: (finder: *Finder, text: string, start: int) -> int {
    needle := finder.needle;
    n := needle.count;
    critical, period := finder.critical, finder.period;
    pos := start;
    memory := 0; // with a periodic needle: how much of the start is known to match

    while pos + n <= text.count {
        // Match v, from the critical position on.
        i := max(critical, memory);
        while i < n && needle[i] == text[pos + i] i += 1;

        if i < n {
            pos += i - critical + 1;
            memory = 0;
            continue;
        }

        // Then u, backwards.
        j := critical - 1;
        while j >= memory && needle[j] == text[pos + j] j -= 1;
        if j < memory return pos;

        pos += period;
        if finder.periodic memory = n - period;
    }

    return -1;
}

// The mirror of two_way_forward on the needle and text read backwards: matches ending at or
// before `last + 1`, right to left.
two_way_backward :: (finder: *Finder, text: string, last: int) -> int {
    needle := finder.needle;
    n := needle.count;
    critical, period := finder.reverse_critical, finder.reverse_period;
    // `stop` is one past the match's last byte; reading backwards, offset k is needle[n - 1 - k].
    stop := min(last + 1, text.count);
    memory := 0;

    while stop - n >= 0 {
        i := max(critical, memory);
        while i < n && needle[n - 1 - i] == text[stop - 1 - i] i += 1;

        if i < n {
            stop -= i - critical + 1;
            memory = 0;
            continue;
        }

        j := critical - 1;
        while j >= memory && needle[n - 1 - j] == text[stop - 1 - j] j -= 1;
        if j < memory return stop - n;

        stop -= period;
        if finder.reverse_periodic memory = n - period;
    }

    return -1;
}
