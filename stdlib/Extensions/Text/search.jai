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
// at = Text.find_not(text, #char " "); // the first byte that is not a space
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

    set := make_byte_set(bytes);

    return find_last(*set, text, end);
}

// The first byte that is not `byte` at or after `start`, or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find_not("   indented", #char " ") == 3);
// assert(Text.find_not("---", #char "-") == -1);
// ```
find_not :: inline (text: string, byte: u8, start := 0) -> int {
    return find_other_byte(text, byte, start);
}

// The first byte that is none of `bytes` at or after `start`, or -1. Build a [Byte_Set] yourself
// to skip the same bytes many times.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find_not_any(" \t name", .[#char " ", #char "\t"]) == 3);
// assert(Text.find_not_any("\n\n", .[#char "\r", #char "\n"]) == -1);
// ```
find_not_any :: (text: string, bytes: [] u8, start := 0) -> int {
    if bytes.count == 1 return find_other_byte(text, bytes[0], start);
    set := make_byte_set(bytes);

    return find_not(*set, text, start);
}

// The last byte that is not `byte` before `end` (-1: the end of the text), or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find_last_not("path///", #char "/") == 3);
// ```
find_last_not :: inline (text: string, byte: u8, end := -1) -> int {
    return find_last_other_byte(text, byte, end);
}

// The last byte that is none of `bytes` before `end` (-1: the end of the text), or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// assert(Text.find_last_not_any("line \r\n", .[#char " ", #char "\r", #char "\n"]) == 3);
// ```
find_last_not_any :: (text: string, bytes: [] u8, end := -1) -> int {
    if bytes.count == 1 return find_last_other_byte(text, bytes[0], end);
    set := make_byte_set(bytes);

    return find_last_not(*set, text, end);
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
    // Membership: bit h of rows[half][l] is the byte whose low nibble is l and whose high nibble is
    // h, plus 8 in the second half.
    rows: [2] u8x16;
    // The same in one table pair, for a set whose bytes have at most 8 high nibbles (not `wide`):
    // each of those gets a bit, `low` holds the bits per low nibble and `high` per high nibble.
    low, high: u8x16;
    wide: bool;
    single: s16 = -1; // the set's only byte, or -1: then a plain compare finds it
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
    if bytes.count == 0 return set;

    first := bytes[0];
    others: u8 = 0; // the bits in which any byte differs from the first
    high_nibbles: u32 = 0;

    for bytes {
        set.rows[it >> 7].lanes[it & 15] |= cast(u8) (1 << ((it >> 4) & 7));
        high_nibbles |= (cast(u32) 1) << (it >> 4);
        others |= it ^ first;
    }

    if others == 0 set.single = first;

    used := 0;

    for h: 0..15 if high_nibbles & ((cast(u32) 1) << h) {
        if used == 8 {
            set.wide = true;
            break;
        }

        bit := cast(u8) (1 << used);
        member := cast(u8) (1 << (h & 7));
        row := *set.rows[h >> 3];

        used += 1;
        set.high.lanes[h] = bit;

        for l: 0..15 if row.lanes[l] & member set.low.lanes[l] |= bit;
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
    return ((set.rows[byte >> 7].lanes[byte & 15] >> ((byte >> 4) & 7)) & 1) != 0;
}

// The first byte of the set at or after `start`, or -1.
find :: (set: *Byte_Set, text: string, start := 0) -> int {
    if set.wide return find_wide(set, text, start);

    return find_in_set(set, text, start);
}

// The last byte of the set before `end` (-1: the end of the text), or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// operators := Text.make_byte_set(.[#char "+", #char "-", #char "*", #char "/"]);
// assert(Text.find_last(*operators, "a*b+cd") == 3);
// ```
find_last :: (set: *Byte_Set, text: string, end := -1) -> int {
    return find_last_wide(set, text, end);
}

// The first byte outside the set at or after `start`, or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// spaces := Text.make_byte_set(.[#char " ", #char "\t", #char "\n"]);
// assert(Text.find_not(*spaces, " \t\nwords") == 3);
// ```
find_not :: (set: *Byte_Set, text: string, start := 0) -> int {
    // Often the very next byte, which needs no search.
    i := max(start, 0);
    if i < text.count && !contains(set, text[i]) return i;

    others := complement(set);

    return find_wide(*others, text, start);
}

// The last byte outside the set before `end` (-1: the end of the text), or -1.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// spaces := Text.make_byte_set(.[#char " ", #char "\t", #char "\n"]);
// assert(Text.find_last_not(*spaces, "words \t\n") == 4);
// ```
find_last_not :: (set: *Byte_Set, text: string, end := -1) -> int {
    i := ifx end < 0 || end > text.count then text.count else end;
    if i > 0 && !contains(set, text[i - 1]) return i - 1;

    others := complement(set);

    return find_last_wide(*others, text, end);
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
    first := finder.first_byte;
    second := finder.second_byte;
    one := text.data + finder.first_offset;
    two := text.data + finder.second_offset;

    if last_start - i + 1 < LANES {
        while i <= last_start {
            if one[i] == first && two[i] == second && memcmp(text.data + i, needle.data, needle.count) == 0 return i;
            i += 1;
        }

        return -1;
    }

    firsts := splat(Bytes, first);
    seconds := splat(Bytes, second);
    // Candidates that turned out wrong. While they stay rare compared with the bytes scanned, the
    // vector loop wins; once they don't, the needle and text are the kind that defeat it, and
    // Two-Way takes over to stay linear.
    misses := 0;

    while i + LANES - 1 <= last_start {
        // Four chunks of candidates per branch while none of them fit.
        if i + 4 * LANES - 1 <= last_start {
            m0 := eq(load(Bytes, one + i), firsts) & eq(load(Bytes, two + i), seconds);
            m1 := eq(load(Bytes, one + i + LANES), firsts) & eq(load(Bytes, two + i + LANES), seconds);
            m2 := eq(load(Bytes, one + i + 2 * LANES), firsts) & eq(load(Bytes, two + i + 2 * LANES), seconds);
            m3 := eq(load(Bytes, one + i + 3 * LANES), firsts) & eq(load(Bytes, two + i + 3 * LANES), seconds);

            if !any(m0 | m1 | m2 | m3) {
                i += 4 * LANES;
                continue;
            }
        }

        bits := to_bits(eq(load(Bytes, one + i), firsts) & eq(load(Bytes, two + i), seconds));
        while bits {
            candidate := i + trailing_zeros(bits);
            if memcmp(text.data + candidate, needle.data, needle.count) == 0 return candidate;
            misses += 1;
            bits &= bits - 1;
        }

        i += LANES;
        if misses > 8 && misses * 32 > i - start return two_way_forward(needle, text, i);
    }

    if i > last_start return -1;

    // The last chunk overlaps the one before; its lanes before i were already checked.
    base := last_start + 1 - LANES;
    bits := to_bits(eq(load(Bytes, one + base), firsts) & eq(load(Bytes, two + base), seconds)) >> (i - base);

    while bits {
        candidate := i + trailing_zeros(bits);
        if memcmp(text.data + candidate, needle.data, needle.count) == 0 return candidate;
        bits &= bits - 1;
    }

    return -1;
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
    first := finder.first_byte;
    second := finder.second_byte;
    one := text.data + finder.first_offset;
    two := text.data + finder.second_offset;

    if i < LANES {
        while i > 0 {
            i -= 1;
            if one[i] == first && two[i] == second && memcmp(text.data + i, needle.data, needle.count) == 0 return i;
        }

        return -1;
    }

    firsts := splat(Bytes, first);
    seconds := splat(Bytes, second);
    misses := 0;

    while i >= LANES {
        if i >= 4 * LANES {
            base := i - 4 * LANES;
            m0 := eq(load(Bytes, one + base), firsts) & eq(load(Bytes, two + base), seconds);
            m1 := eq(load(Bytes, one + base + LANES), firsts) & eq(load(Bytes, two + base + LANES), seconds);
            m2 := eq(load(Bytes, one + base + 2 * LANES), firsts) & eq(load(Bytes, two + base + 2 * LANES), seconds);
            m3 := eq(load(Bytes, one + base + 3 * LANES), firsts) & eq(load(Bytes, two + base + 3 * LANES), seconds);

            if !any(m0 | m1 | m2 | m3) {
                i = base;
                continue;
            }
        }

        base := i - LANES;
        bits := to_bits(eq(load(Bytes, one + base), firsts) & eq(load(Bytes, two + base), seconds));

        while bits {
            top := 63 - leading_zeros(bits);
            if memcmp(text.data + base + top, needle.data, needle.count) == 0 return base + top;
            misses += 1;
            bits &= ~((cast(u64) 1) << top);
        }

        i = base;
        if misses > 8 && misses * 32 > end - i return two_way_backward(needle, text, i + needle.count - 2);
    }

    if i == 0 return -1;

    // The first chunk overlaps the one after; only its lanes below i are left to check.
    bits := to_bits(eq(load(Bytes, one), firsts) & eq(load(Bytes, two), seconds)) & (((cast(u64) 1) << i) - 1);

    while bits {
        top := 63 - leading_zeros(bits);
        if memcmp(text.data + top, needle.data, needle.count) == 0 return top;
        bits &= ~((cast(u64) 1) << top);
    }

    return -1;
}

// Every search is five declarations. `_body` is the search over any vector type, `_narrow` compiles
// it for 16 bytes at a time, on every processor, and `_wide` for 32, with AVX2. `_wide` hands
// texts under two chunks to `_narrow`, which has a better loop for them. The search itself calls
// through `_table`: the first call (`_first`) puts the version for this processor there
// (pick_target), so no call checks the processor.
//
// The loops are macros and nothing here is generated by compile-time code, so importing the module
// costs a program nothing for the searches it does not call.
#scope_module

find_byte_body :: ($V: Type, text: string, byte: u8, start := 0) -> int #expand {
    return forward_search(V, text, start, "eq(chunk, `byte)", "c == `byte");
}

find_byte_narrow :: no_inline (text: string, byte: u8, start := 0) -> int {
    return find_byte_body(u8x16, text, byte, start);
}

find_byte_wide :: no_inline (text: string, byte: u8, start := 0) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return find_byte_narrow(text, byte, start);
    return find_byte_body(u8x32, text, byte, start);
}

find_byte_table: type_of(find_byte_narrow) = find_byte_first;

find_byte_first :: (text: string, byte: u8, start := 0) -> int {
    find_byte_table = pick_target(find_byte_narrow, avx2 = find_byte_wide);
    return find_byte_table(text, byte, start);
}

find_byte :: (text: string, byte: u8, start := 0) -> int {
    return find_byte_table(text, byte, start);
}

find_two_body :: ($V: Type, text: string, a: u8, b: u8, start := 0) -> int #expand {
    return forward_search(V, text, start, "eq(chunk, `a) | eq(chunk, `b)", "c == `a || c == `b");
}

find_two_narrow :: no_inline (text: string, a: u8, b: u8, start := 0) -> int {
    return find_two_body(u8x16, text, a, b, start);
}

find_two_wide :: no_inline (text: string, a: u8, b: u8, start := 0) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return find_two_narrow(text, a, b, start);
    return find_two_body(u8x32, text, a, b, start);
}

find_two_table: type_of(find_two_narrow) = find_two_first;

find_two_first :: (text: string, a: u8, b: u8, start := 0) -> int {
    find_two_table = pick_target(find_two_narrow, avx2 = find_two_wide);
    return find_two_table(text, a, b, start);
}

find_two :: (text: string, a: u8, b: u8, start := 0) -> int {
    return find_two_table(text, a, b, start);
}

find_three_body :: ($V: Type, text: string, a: u8, b: u8, c: u8, start := 0) -> int #expand {
    return forward_search(V, text, start, "eq(chunk, `a) | eq(chunk, `b) | eq(chunk, `c)", "c == `a || c == `b || c == `c");
}

find_three_narrow :: no_inline (text: string, a: u8, b: u8, c: u8, start := 0) -> int {
    return find_three_body(u8x16, text, a, b, c, start);
}

find_three_wide :: no_inline (text: string, a: u8, b: u8, c: u8, start := 0) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return find_three_narrow(text, a, b, c, start);
    return find_three_body(u8x32, text, a, b, c, start);
}

find_three_table: type_of(find_three_narrow) = find_three_first;

find_three_first :: (text: string, a: u8, b: u8, c: u8, start := 0) -> int {
    find_three_table = pick_target(find_three_narrow, avx2 = find_three_wide);
    return find_three_table(text, a, b, c, start);
}

find_three :: (text: string, a: u8, b: u8, c: u8, start := 0) -> int {
    return find_three_table(text, a, b, c, start);
}

find_last_byte_body :: ($V: Type, text: string, byte: u8, end := -1) -> int #expand {
    return backward_search(V, text, end, "eq(chunk, `byte)", "c == `byte");
}

find_last_byte_narrow :: no_inline (text: string, byte: u8, end := -1) -> int {
    return find_last_byte_body(u8x16, text, byte, end);
}

find_last_byte_wide :: no_inline (text: string, byte: u8, end := -1) -> int #target_features "avx2" {
    if (ifx end < 0 || end > text.count then text.count else end) < 64 return find_last_byte_narrow(text, byte, end);
    return find_last_byte_body(u8x32, text, byte, end);
}

find_last_byte_table: type_of(find_last_byte_narrow) = find_last_byte_first;

find_last_byte_first :: (text: string, byte: u8, end := -1) -> int {
    find_last_byte_table = pick_target(find_last_byte_narrow, avx2 = find_last_byte_wide);
    return find_last_byte_table(text, byte, end);
}

find_last_byte :: (text: string, byte: u8, end := -1) -> int {
    return find_last_byte_table(text, byte, end);
}

find_last_two_body :: ($V: Type, text: string, a: u8, b: u8, end := -1) -> int #expand {
    return backward_search(V, text, end, "eq(chunk, `a) | eq(chunk, `b)", "c == `a || c == `b");
}

find_last_two_narrow :: no_inline (text: string, a: u8, b: u8, end := -1) -> int {
    return find_last_two_body(u8x16, text, a, b, end);
}

find_last_two_wide :: no_inline (text: string, a: u8, b: u8, end := -1) -> int #target_features "avx2" {
    if (ifx end < 0 || end > text.count then text.count else end) < 64 return find_last_two_narrow(text, a, b, end);
    return find_last_two_body(u8x32, text, a, b, end);
}

find_last_two_table: type_of(find_last_two_narrow) = find_last_two_first;

find_last_two_first :: (text: string, a: u8, b: u8, end := -1) -> int {
    find_last_two_table = pick_target(find_last_two_narrow, avx2 = find_last_two_wide);
    return find_last_two_table(text, a, b, end);
}

find_last_two :: (text: string, a: u8, b: u8, end := -1) -> int {
    return find_last_two_table(text, a, b, end);
}

find_last_three_body :: ($V: Type, text: string, a: u8, b: u8, c: u8, end := -1) -> int #expand {
    return backward_search(V, text, end, "eq(chunk, `a) | eq(chunk, `b) | eq(chunk, `c)", "c == `a || c == `b || c == `c");
}

find_last_three_narrow :: no_inline (text: string, a: u8, b: u8, c: u8, end := -1) -> int {
    return find_last_three_body(u8x16, text, a, b, c, end);
}

find_last_three_wide :: no_inline (text: string, a: u8, b: u8, c: u8, end := -1) -> int #target_features "avx2" {
    if (ifx end < 0 || end > text.count then text.count else end) < 64 return find_last_three_narrow(text, a, b, c, end);
    return find_last_three_body(u8x32, text, a, b, c, end);
}

find_last_three_table: type_of(find_last_three_narrow) = find_last_three_first;

find_last_three_first :: (text: string, a: u8, b: u8, c: u8, end := -1) -> int {
    find_last_three_table = pick_target(find_last_three_narrow, avx2 = find_last_three_wide);
    return find_last_three_table(text, a, b, c, end);
}

find_last_three :: (text: string, a: u8, b: u8, c: u8, end := -1) -> int {
    return find_last_three_table(text, a, b, c, end);
}

find_other_byte_body :: ($V: Type, text: string, byte: u8, start := 0) -> int #expand {
    return forward_search(V, text, start, "ne(chunk, `byte)", "c != `byte");
}

find_other_byte_narrow :: no_inline (text: string, byte: u8, start := 0) -> int {
    return find_other_byte_body(u8x16, text, byte, start);
}

find_other_byte_wide :: no_inline (text: string, byte: u8, start := 0) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return find_other_byte_narrow(text, byte, start);
    return find_other_byte_body(u8x32, text, byte, start);
}

find_other_byte_table: type_of(find_other_byte_narrow) = find_other_byte_first;

find_other_byte_first :: (text: string, byte: u8, start := 0) -> int {
    find_other_byte_table = pick_target(find_other_byte_narrow, avx2 = find_other_byte_wide);
    return find_other_byte_table(text, byte, start);
}

find_other_byte :: (text: string, byte: u8, start := 0) -> int {
    return find_other_byte_table(text, byte, start);
}

find_last_other_byte_body :: ($V: Type, text: string, byte: u8, end := -1) -> int #expand {
    return backward_search(V, text, end, "ne(chunk, `byte)", "c != `byte");
}

find_last_other_byte_narrow :: no_inline (text: string, byte: u8, end := -1) -> int {
    return find_last_other_byte_body(u8x16, text, byte, end);
}

find_last_other_byte_wide :: no_inline (text: string, byte: u8, end := -1) -> int #target_features "avx2" {
    if (ifx end < 0 || end > text.count then text.count else end) < 64 return find_last_other_byte_narrow(text, byte, end);
    return find_last_other_byte_body(u8x32, text, byte, end);
}

find_last_other_byte_table: type_of(find_last_other_byte_narrow) = find_last_other_byte_first;

find_last_other_byte_first :: (text: string, byte: u8, end := -1) -> int {
    find_last_other_byte_table = pick_target(find_last_other_byte_narrow, avx2 = find_last_other_byte_wide);
    return find_last_other_byte_table(text, byte, end);
}

find_last_other_byte :: (text: string, byte: u8, end := -1) -> int {
    return find_last_other_byte_table(text, byte, end);
}

count_byte_body :: inline ($V: Type, text: string, byte: u8) -> int {
    Bytes :: V;
    LANES :: V.N;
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
}

count_byte_narrow :: no_inline (text: string, byte: u8) -> int {
    return count_byte_body(u8x16, text, byte);
}

count_byte_wide :: no_inline (text: string, byte: u8) -> int #target_features "avx2" {
    if text.count < 64 return count_byte_narrow(text, byte);
    return count_byte_body(u8x32, text, byte);
}

count_byte_table: type_of(count_byte_narrow) = count_byte_first;

count_byte_first :: (text: string, byte: u8) -> int {
    count_byte_table = pick_target(count_byte_narrow, avx2 = count_byte_wide);
    return count_byte_table(text, byte);
}

count_byte :: (text: string, byte: u8) -> int {
    return count_byte_table(text, byte);
}

find_finder_narrow :: no_inline (finder: *Finder, text: string, start := 0) -> int {
    return find_finder_body(u8x16, finder, text, start);
}

find_finder_wide :: no_inline (finder: *Finder, text: string, start := 0) -> int #target_features "avx2" {
    if text.count - max(start, 0) < 64 return find_finder_narrow(finder, text, start);
    return find_finder_body(u8x32, finder, text, start);
}

find_finder_table: type_of(find_finder_narrow) = find_finder_first;

find_finder_first :: (finder: *Finder, text: string, start := 0) -> int {
    find_finder_table = pick_target(find_finder_narrow, avx2 = find_finder_wide);
    return find_finder_table(finder, text, start);
}

find_finder :: (finder: *Finder, text: string, start := 0) -> int {
    return find_finder_table(finder, text, start);
}

find_last_finder_narrow :: no_inline (finder: *Finder, text: string, end := -1) -> int {
    return find_last_finder_body(u8x16, finder, text, end);
}

find_last_finder_wide :: no_inline (finder: *Finder, text: string, end := -1) -> int #target_features "avx2" {
    if (ifx end < 0 || end > text.count then text.count else end) < 64 return find_last_finder_narrow(finder, text, end);
    return find_last_finder_body(u8x32, finder, text, end);
}

find_last_finder_table: type_of(find_last_finder_narrow) = find_last_finder_first;

find_last_finder_first :: (finder: *Finder, text: string, end := -1) -> int {
    find_last_finder_table = pick_target(find_last_finder_narrow, avx2 = find_last_finder_wide);
    return find_last_finder_table(finder, text, end);
}

find_last_finder :: (finder: *Finder, text: string, end := -1) -> int {
    return find_last_finder_table(finder, text, end);
}

// The searches for sets look bytes up in tables, which the x86 baseline has no instruction for, so
// they come in three versions: `_sse42`, `_avx2`, and `_baseline`, which on x86 tests one bit per
// byte instead. Elsewhere the baseline has the instruction.
#scope_module

find_in_set_body :: ($V: Type, set: *Byte_Set, text: string, start: int) -> int #expand {
    low, high := set.low, set.high;
    return forward_search(V, text, start, "in_set(chunk, `low, `high)", "contains(`set, c)");
}

find_in_set_baseline :: no_inline (set: *Byte_Set, text: string, start: int) -> int {
    #if X86 {
        return scalar_search(text, start, "contains(`set, c)");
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

pair_search_body :: ($V: Type, text: string, first: *Byte_Set, second: *Byte_Set, gap: int, start: int) -> int #expand {
    low_a, high_a := first.low, first.high;
    low_b, high_b := second.low, second.high;
    return forward_search(V, text, start, "in_set(chunk, `low_a, `high_a) & in_set(load(Bytes, at + `gap), `low_b, `high_b)", "contains(`first, c) && contains(`second, text.data[i + `gap])");
}

pair_search_baseline :: no_inline (text: string, first: *Byte_Set, second: *Byte_Set, gap: int, start: int) -> int {
    #if X86 {
        return scalar_search(text, start, "contains(`first, c) && contains(`second, text.data[i + `gap])");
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

triple_search_body :: ($V: Type, text: string, first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, start: int) -> int #expand {
    low_a, high_a := first.low, first.high;
    low_b, high_b := second.low, second.high;
    low_c, high_c := third.low, third.high;
    return forward_search(V, text, start, "in_set(chunk, `low_a, `high_a) & in_set(load(Bytes, at + `gap_2), `low_b, `high_b) & in_set(load(Bytes, at + `gap_3), `low_c, `high_c)", "contains(`first, c) && contains(`second, text.data[i + `gap_2]) && contains(`third, text.data[i + `gap_3])");
}

triple_search_baseline :: no_inline (text: string, first: *Byte_Set, second: *Byte_Set, third: *Byte_Set, gap_2: int, gap_3: int, start: int) -> int {
    #if X86 {
        return scalar_search(text, start, "contains(`first, c) && contains(`second, text.data[i + `gap_2]) && contains(`third, text.data[i + `gap_3])");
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

// Looks bytes up in the whole membership table, so it works for every set, wide or not, and for a
// complement.
find_wide_body :: ($V: Type, set: *Byte_Set, text: string, start: int) -> int #expand {
    rows_0, rows_1 := set.rows[0], set.rows[1];
    return forward_search(V, text, start, "in_rows(chunk, `rows_0, `rows_1)", "contains(`set, c)");
}

find_wide_baseline :: no_inline (set: *Byte_Set, text: string, start: int) -> int {
    #if X86 {
        return scalar_search(text, start, "contains(`set, c)");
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

find_last_wide_body :: ($V: Type, set: *Byte_Set, text: string, end: int) -> int #expand {
    rows_0, rows_1 := set.rows[0], set.rows[1];
    return backward_search(V, text, end, "in_rows(chunk, `rows_0, `rows_1)", "contains(`set, c)");
}

find_last_wide_baseline :: no_inline (set: *Byte_Set, text: string, end: int) -> int {
    #if X86 {
        return scalar_last_search(text, end, "contains(`set, c)");
    } else {
        return find_last_wide_body(u8x16, set, text, end);
    }
}

find_last_wide_sse42 :: no_inline (set: *Byte_Set, text: string, end: int) -> int #target_features "sse4.2" {
    return find_last_wide_body(u8x16, set, text, end);
}

find_last_wide_avx2 :: no_inline (set: *Byte_Set, text: string, end: int) -> int #target_features "avx2" {
    if (ifx end < 0 || end > text.count then text.count else end) < 64 return find_last_wide_sse42(set, text, end);
    return find_last_wide_body(u8x32, set, text, end);
}

find_last_wide_table: type_of(find_last_wide_baseline) = find_last_wide_first;

find_last_wide_first :: (set: *Byte_Set, text: string, end: int) -> int {
    find_last_wide_table = pick_target(find_last_wide_baseline, sse42 = find_last_wide_sse42, avx2 = find_last_wide_avx2);
    return find_last_wide_table(set, text, end);
}

find_last_wide :: (set: *Byte_Set, text: string, end: int) -> int {
    return find_last_wide_table(set, text, end);
}

in_set :: inline (chunk: Vector(u8, $N), low: u8x16, high: u8x16) -> Mask(u8, N) {
    return ne(lookup(low, chunk & 15) & lookup(high, chunk >> 4), 0);
}

// The row bit of each high nibble, per half: none for a nibble of the other half.
ROW_BITS_0 :: #run row_bits(0);
ROW_BITS_1 :: #run row_bits(8);

row_bits :: (from: int) -> u8x16 {
    bits: u8x16;
    for 0..7 bits.lanes[from + it] = cast(u8) (1 << it);
    return bits;
}

in_rows :: inline (chunk: Vector(u8, $N), rows_0: u8x16, rows_1: u8x16) -> Mask(u8, N) {
    low := chunk & 15;
    high := chunk >> 4;
    return ne((lookup(rows_0, low) & lookup(ROW_BITS_0, high)) | (lookup(rows_1, low) & lookup(ROW_BITS_1, high)), 0);
}

// The bytes outside `set`, for the searches that read only `rows`.
complement :: (set: *Byte_Set) -> Byte_Set {
    others: Byte_Set;
    others.rows[0] = ~set.rows[0];
    others.rows[1] = ~set.rows[1];
    others.wide = true;

    return others;
}

// The same searches for sets of one byte each: a compare instead of two table lookups.
pair_bytes_search :: no_inline (text: string, a: u8, b: u8, gap: int, start: int) -> int {
    return forward_search(Bytes, text, start, "eq(chunk, `a) & eq(load(Bytes, at + `gap), `b)", "c == `a && text.data[i + `gap] == `b");
}

triple_bytes_search :: no_inline (text: string, a: u8, b: u8, c3: u8, gap_2: int, gap_3: int, start: int) -> int {
    return forward_search(Bytes, text, start, "eq(chunk, `a) & eq(load(Bytes, at + `gap_2), `b) & eq(load(Bytes, at + `gap_3), `c3)", "c == `a && text.data[i + `gap_2] == `b && text.data[i + `gap_3] == `c3");
}

#import "Basic";
#import "Extensions/SIMD";

Bytes :: u8x16;
LANES :: 16;

X86 :: CPU == .X64 || ARCHITECTURE == .X86;

// The first i at or after `start` whose byte `c` passes `hit` (as in forward_search), or -1.
scalar_search :: (text: string, start: int, $hit: string) -> int #expand {
    i := max(start, 0);

    while i < text.count {
        c := text[i];
        if #insert hit return i;
        i += 1;
    }

    return -1;
}

// The last i before `end` (-1: the end of the text) whose byte `c` passes `hit`, or -1.
scalar_last_search :: (text: string, end: int, $hit: string) -> int #expand {
    i := ifx end < 0 || end > text.count then text.count else end;

    while i > 0 {
        i -= 1;
        c := text[i];
        if #insert hit return i;
    }

    return -1;
}

// The chunked loop shared by the forward byte searches. `mask` is the source of a Mask made from
// `chunk` (which was loaded from `at`), and `hit` of a test of one byte `c` (text[i]). In both, a
// name with a backtick is the caller's. The last partial chunk is read again overlapping the one
// before.
forward_search :: ($Bytes: Type, text: string, start: int, $mask: string, $hit: string) -> int #expand {
    LANES :: Bytes.N;

    i := max(start, 0);

    if text.count - i >= LANES {
        // Four chunks at a time, combined, so the loop branches once per 64 bytes.
        while i + 4 * LANES <= text.count {
            at := text.data + i;
            chunk := load(Bytes, at);
            m0 := #insert mask;

            at += LANES;
            chunk = load(Bytes, at);
            m1 := #insert mask;

            at += LANES;
            chunk = load(Bytes, at);
            m2 := #insert mask;

            at += LANES;
            chunk = load(Bytes, at);
            m3 := #insert mask;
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
            m := #insert mask;

            if any(m) return i + first_true(m);

            i += LANES;
        }

        if i < text.count {
            last := text.count - LANES;
            at := text.data + last;
            chunk := load(Bytes, at);
            m := #insert mask;
            // Lanes before i were already checked.
            bits := to_bits(m) >> (i - last);

            if bits return i + trailing_zeros(bits);
        }

        return -1;
    }

    if text.count - i >= 8 {
        // Two chunks of 8, the second overlapping the first.
        Bytes :: Vector(u8, 8);
        at := text.data + i;
        chunk := load(Bytes, at);
        m := #insert mask;

        if any(m) return i + first_true(m);

        i = text.count - 8;
        at = text.data + i;
        chunk = load(Bytes, at);
        m = #insert mask;
        if any(m) return i + first_true(m);

        return -1;
    }

    while i < text.count {
        c := text[i];
        if #insert hit return i;
        i += 1;
    }

    return -1;
}

// The backward byte searches: the same loop from `end` down.
backward_search :: ($Bytes: Type, text: string, end: int, $mask: string, $hit: string) -> int #expand {
    LANES :: Bytes.N;

    i := ifx end < 0 || end > text.count then text.count else end; // one past the next byte to check

    if i >= LANES {
        while i >= 4 * LANES {
            p := text.data + i - 4 * LANES;
            chunk := load(Bytes, p + 3 * LANES);
            m3 := #insert mask;

            chunk = load(Bytes, p + 2 * LANES);
            m2 := #insert mask;

            chunk = load(Bytes, p + LANES);
            m1 := #insert mask;

            chunk = load(Bytes, p);
            m0 := #insert mask;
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
            m := #insert mask;
            if any(m) return i - LANES + last_true(m);
            i -= LANES;
        }

        if i > 0 {
            chunk := load(Bytes, text.data);
            m := #insert mask;
            // Only lanes below i are left to check.
            bits := to_bits(m) & (((cast(u64) 1) << i) - 1);

            if bits return 63 - leading_zeros(bits);
        }

        return -1;
    }

    if i >= 8 {
        // Two chunks of 8, the second overlapping the first.
        Bytes :: Vector(u8, 8);
        chunk := load(Bytes, text.data + i - 8);
        m := #insert mask;

        if any(m) return i - 8 + last_true(m);

        chunk = load(Bytes, text.data);
        m = #insert mask;
        if any(m) return last_true(m);

        return -1;
    }

    while i > 0 {
        i -= 1;
        c := text[i];
        if #insert hit return i;
    }

    return -1;
}

sum_lanes :: (sums: Vector(u8, $N)) -> int {
    total := 0;
    for 0..N - 1 total += sums[it];
    return total;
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

two_way_forward :: (needle: string, text: string, start: int) -> int {
    n := needle.count;
    critical, period, periodic := factorize(needle, false);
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
        if periodic memory = n - period;
    }

    return -1;
}

// The mirror of two_way_forward on the needle and text read backwards: matches ending at or
// before `last + 1`, right to left.
two_way_backward :: (needle: string, text: string, last: int) -> int {
    n := needle.count;
    critical, period, periodic := factorize(needle, true);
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
        if periodic memory = n - period;
    }

    return -1;
}
