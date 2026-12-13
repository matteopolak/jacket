#import "Extensions/Utf8";

PATTERN_PIECES :: string.["a", "b", "ab", ".", "*", "+", "?", "|", "(", ")", "(?:", "(?<n>", "[", "]", "[^", "a-z", "\\d", "\\w", "\\b", "^", "$", "{2}", "{1,3}", "{,2}", "\\", "(?i)", "(?m)", "(?s)", "(?U)", "(?x)", "\\p{L}", "\\x41", "é", "-", " ", "#"];

regex_random_pattern :: (r: *Rng) -> string {
    if chance(r, 5) return gen(r, string);

    builder: String_Builder;

    for 0..below(r, 12) append(*builder, PATTERN_PIECES[below(r, PATTERN_PIECES.count)]);

    return builder_to_string(*builder,, temp);
}

regex_random_text :: (r: *Rng) -> string {
    if chance(r, 4) return gen(r, string);

    pieces := string.["a", "b", "ab", "A", " ", "\n", "\r\n", "é", "1", "-", "xyz", "日本"];
    builder: String_Builder;

    for 0..below(r, 12) append(*builder, pieces[below(r, pieces.count)]);

    return builder_to_string(*builder,, temp);
}

regex_random_options :: (r: *Rng) -> Target.Regex_Options {
    options: Target.Regex_Options;
    options.case_insensitive = chance(r, 3);
    options.multi_line = chance(r, 3);
    options.dot_all = chance(r, 3);
    options.swap_greed = chance(r, 4);
    options.ignore_space = chance(r, 4);
    options.crlf = chance(r, 4);
    options.unicode = !chance(r, 4);

    return options;
}

// Compiling any pattern either works or reports where it failed; whatever compiles matches consistently:
// matches are ordered, disjoint and inside the text, captures agree with find, and split and replace rebuild the text.
fuzz_regex_consistent :: (r: *Rng) {
    pattern := regex_random_pattern(r);
    re, error := Target.compile(pattern, regex_random_options(r));
    ok := error.kind == .NONE;

    if !ok {
        assert(error.offset >= 0 && error.offset <= pattern.count, "error offset lies in the pattern");
        return;
    }

    defer Target.free(*re);
    text := regex_random_text(r);

    matches := Target.find_all(*re, text);

    defer array_free(matches);

    at := 0;

    for matches {
        assert(it.start >= at && it.end >= it.start && it.end <= text.count, "matches are ordered and inside the text");
        assert(it.text.count == it.end - it.start, "match text has the range's length");
        if it.text.count assert(it.text.data == text.data + it.start, "match text is a view of the range");
        at = it.end;
    }

    first, found := Target.find(*re, text);

    assert(found == (matches.count > 0), "find agrees with find_all");
    if found assert(first.start == matches[0].start && first.end == matches[0].end, "find returns the first match");

    assert(Target.is_match(*re, text) == found, "is_match agrees with find");

    caps, has := Target.captures(*re, text);

    defer array_free(caps.slots);

    assert(has == found, "captures agrees with find");

    if has {
        assert(caps.slots.count == 2 * (re.group_count + 1), "one start and end per group");
        start, end := Target.span(caps, 0);

        assert(start == first.start && end == first.end, "group 0 is the match");

        for 0..re.group_count {
            s, e := Target.span(caps, it);
            if s < 0 continue;
            assert(s <= e && e <= text.count, "a group lies inside the text");
        }
    }

    parts := Target.split(*re, text);

    defer array_free(parts);

    assert(parts.count == matches.count + 1, "split makes one more part than there are matches");

    rebuilt: String_Builder;

    for parts {
        append(*rebuilt, it);
        if it_index < matches.count append(*rebuilt, matches[it_index].text);
    }

    assert(builder_to_string(*rebuilt,, temp) == text, "split parts and matches rebuild the text");

    same := Target.replace_all(*re, text, "$0");

    defer free(same);

    assert(same == text, "replacing each match with itself changes nothing");
}

// Escaped text compiles to a pattern that matches exactly that text.
fuzz_regex_escape :: (r: *Rng) {
    literal := gen(r, string);
    if !is_valid(literal) return;

    pattern := Target.escape(literal);

    defer free(pattern);

    re, error := Target.compile(pattern);
    ok := error.kind == .NONE;

    assert(ok, "an escaped literal compiles");
    defer Target.free(*re);

    found, has := Target.find(*re, literal);

    assert(has && found.start == 0 && found.end == literal.count, "an escaped literal matches itself");

    prefixed: String_Builder;

    append(*prefixed, "<");
    append(*prefixed, literal);

    inside, has_inside := Target.find(*re, builder_to_string(*prefixed,, temp));

    assert(has_inside && inside.text == literal, "an escaped literal matches inside text");
    assert(inside.start <= 1, "an escaped literal matches at the first place it occurs");
}

// Matching a long run of one letter against nested repetition stays fast: no backtracking blow-up.
fuzz_regex_linear :: (r: *Rng) {
    depth := 1 + below(r, 4);
    pattern: String_Builder;

    for 1..depth append(*pattern, "(");

    append(*pattern, "a+");
    for 1..depth append(*pattern, ")+");

    append(*pattern, "$");

    re, error_ok := Target.compile(builder_to_string(*pattern,, temp));
    ok := error_ok.kind == .NONE;

    assert(ok, "nested repetition compiles");
    defer Target.free(*re);

    text: [..] u8;
    text.allocator = temp;

    for 1..2000 array_add(*text, #char "a");

    array_add(*text, #char "b");

    assert(!Target.is_match(*re, string.{ text.count, text.data }), "no match, in linear time");
}
