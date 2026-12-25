// Trimming, splitting, joining, replacing and ASCII case. Results that are pieces of the input are slices of it; results
// that are new text are allocated with `context.allocator` and freed by the caller.

// Whether `c` is ASCII white space: space, tab, line feed, vertical tab, form feed or carriage return.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.is_space(#char " ") && Text.is_space(#char "\n"));
// assert(!Text.is_space(#char "a"));
// ```
is_space :: (c: u8) -> bool {
    return c == #char " " || (c >= 9 && c <= 13);
}

// `text` without the leading and trailing bytes that are in `set` (white space by default), as a slice of `text`.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.trim("  a b \n") == "a b");
// assert(Text.trim("xxaxx", "x") == "a");
// assert(Text.trim("   ") == "");
// ```
trim :: (text: string, set := " \t\n\x0b\x0c\r") -> string {
    return trim_end(trim_start(text, set), set);
}

// `text` without the leading bytes that are in `set`.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.trim_start("  a ") == "a ");
// ```
trim_start :: (text: string, set := " \t\n\x0b\x0c\r") -> string {
    at := 0;

    while at < text.count && find(set, text[at]) >= 0 at += 1;

    return slice(text, at, text.count);
}

// `text` without the trailing bytes that are in `set`.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.trim_end("  a ") == "  a");
// ```
trim_end :: (text: string, set := " \t\n\x0b\x0c\r") -> string {
    stop := text.count;

    while stop > 0 && find(set, text[stop - 1]) >= 0 stop -= 1;

    return slice(text, 0, stop);
}

// Whether `text` begins with `prefix`.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.starts_with("hello", "he") && Text.starts_with("hello", ""));
// assert(!Text.starts_with("he", "hello"));
// ```
starts_with :: (text: string, prefix: string) -> bool {
    return text.count >= prefix.count && memcmp(text.data, prefix.data, prefix.count) == 0;
}

// Whether `text` ends with `suffix`.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.ends_with("hello", "llo") && !Text.ends_with("hello", "hell"));
// ```
ends_with :: (text: string, suffix: string) -> bool {
    return text.count >= suffix.count && memcmp(text.data + text.count - suffix.count, suffix.data, suffix.count) == 0;
}

// Whether `needle` is somewhere in `text`.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.contains("one two", "e t") && !Text.contains("one", "two"));
// ```
contains :: (text: string, needle: string) -> bool {
    return find(text, needle) >= 0;
}

// The pieces of `text` between occurrences of `separator`, as slices of `text`, in a new array that the caller frees with
// `free_parts`. Adjacent separators give empty pieces, and a text with no separator is one piece. `limit` is the most
// pieces to make (the last one holds the rest); `-1` is no limit. An empty `separator` is a mistake and stops the program.
//
// ```jai
// Text :: #import "Extensions/Text";
// parts := Text.split("a,b,,c", ",");
// defer Text.free_parts(parts);
// assert(parts.count == 4 && parts[1] == "b" && parts[2] == "");
//
// limited := Text.split("a,b,c", ",", 2);
// defer Text.free_parts(limited);
// assert(limited.count == 2 && limited[1] == "b,c");
// ```
split :: (text: string, separator: string, limit := -1) -> [] string {
    assert(separator.count > 0, "Text.split: the separator is empty");

    parts: [..] string;
    at := 0;

    while limit < 0 || parts.count < limit - 1 {
        found := find(text, separator, at);

        if found < 0 break;

        array_add(*parts, slice(text, at, found));
        at = found + separator.count;
    }

    array_add(*parts, slice(text, at, text.count));

    return parts;
}

// The lines of `text`, as slices, ending at `\n` or `\r\n`. The last line needs no ending, and a text that ends with a
// line ending has no empty last line. Free the array with `free_parts`.
//
// ```jai
// Text :: #import "Extensions/Text";
// lines := Text.split_lines("a\r\nb\n\nc");
// defer Text.free_parts(lines);
// assert(lines.count == 4 && lines[0] == "a" && lines[2] == "" && lines[3] == "c");
// ```
split_lines :: (text: string) -> [] string {
    lines: [..] string;
    at := 0;

    while at < text.count {
        found := find(text, #char "\n", at);
        stop := ifx found < 0 then text.count else found;
        end := stop;

        if found >= 0 && end > at && text[end - 1] == #char "\r" end -= 1;

        array_add(*lines, slice(text, at, end));
        at = stop + 1;
    }

    return lines;
}

// Frees the array that `split` or `split_lines` returned. The pieces were slices of the text and are not freed.
free_parts :: (parts: [] string) {
    if parts.data array_free(parts);
}

// The pieces with `separator` between them, as a new string the caller frees.
//
// ```jai
// Text :: #import "Extensions/Text";
// joined := Text.join(.["a", "b", "c"], ", ");
// defer free(joined);
// assert(joined == "a, b, c");
// ```
join :: (parts: [] string, separator: string) -> string {
    total := 0;

    for parts total += it.count;

    if parts.count > 1 total += separator.count * (parts.count - 1);

    result := alloc_string(total);
    at := 0;

    for parts {
        if it_index > 0 {
            memcpy(result.data + at, separator.data, separator.count);
            at += separator.count;
        }

        memcpy(result.data + at, it.data, it.count);
        at += it.count;
    }

    return result;
}

// `text` with each `from` (or the first `limit` of them; `-1` is all) changed to `to`, as a new string the caller frees. An
// empty `from` is a mistake and stops the program.
//
// ```jai
// Text :: #import "Extensions/Text";
// changed := Text.replace("a-b-c", "-", "+");
// defer free(changed);
// assert(changed == "a+b+c");
// ```
replace :: (text: string, from: string, to: string, limit := -1) -> string {
    assert(from.count > 0, "Text.replace: the text to replace is empty");

    builder: String_Builder;
    at := 0;
    done := 0;

    while limit < 0 || done < limit {
        found := find(text, from, at);

        if found < 0 break;

        append(*builder, slice(text, at, found));
        append(*builder, to);
        at = found + from.count;
        done += 1;
    }

    append(*builder, slice(text, at, text.count));

    assert(!builder.failed, "Text.replace: out of memory");

    return builder_to_string(*builder);
}

// `text` written `count` times in a row, as a new string the caller frees.
//
// ```jai
// Text :: #import "Extensions/Text";
// repeated := Text.repeat("ab", 3);
// defer free(repeated);
// assert(repeated == "ababab");
// ```
repeat :: (text: string, count: int) -> string {
    assert(count >= 0, "Text.repeat: a negative count");

    result := alloc_string(text.count * count);

    for 0..count - 1 memcpy(result.data + it * text.count, text.data, text.count);

    return result;
}

// `text` with its ASCII capitals made small, as a new string the caller frees. Other bytes, UTF-8 sequences included, are
// copied as they are: this is not Unicode case mapping.
//
// ```jai
// Text :: #import "Extensions/Text";
// small := Text.lower("MiXed 1");
// defer free(small);
// assert(small == "mixed 1");
// ```
lower :: (text: string) -> string {
    result := alloc_string(text.count);

    for 0..text.count - 1 {
        c := text[it];

        result[it] = ifx c >= #char "A" && c <= #char "Z" then c + 32 else c;
    }

    return result;
}

// `text` with its ASCII small letters made capitals, as a new string the caller frees (see `lower`).
//
// ```jai
// Text :: #import "Extensions/Text";
// big := Text.upper("MiXed 1");
// defer free(big);
// assert(big == "MIXED 1");
// ```
upper :: (text: string) -> string {
    result := alloc_string(text.count);

    for 0..text.count - 1 {
        c := text[it];

        result[it] = ifx c >= #char "a" && c <= #char "z" then c - 32 else c;
    }

    return result;
}

// Whether `a` and `b` are the same apart from ASCII case.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.equal_fold("Content-Type", "content-TYPE") && !Text.equal_fold("a", "ab"));
// ```
equal_fold :: (a: string, b: string) -> bool {
    if a.count != b.count return false;

    for 0..a.count - 1 {
        x := a[it];
        y := b[it];

        if x >= #char "A" && x <= #char "Z" x += 32;
        if y >= #char "A" && y <= #char "Z" y += 32;
        if x != y return false;
    }

    return true;
}

#scope_module

slice :: (text: string, from: int, to: int) -> string {
    result: string;

    result.data = text.data + from;
    result.count = to - from;

    return result;
}
