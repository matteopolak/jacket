// Regular expressions with full Unicode support, whose patterns can be compiled while your
// program compiles. [compile] builds one at run time; [Static] builds one at compile time and
// types its named groups. [find], [captures], [replace] and [split] work on either.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// // Compiled while the program compiles: a bad pattern is a compile error, and named
// // groups become typed fields (an integer for a run of digits, an enum for a few words).
// Date :: Regex.Static("(?<year>[0-9]{4})-(?<month>[0-9]{2})-(?<day>[0-9]{2})");
// date, ok := Regex.parse(Date, "2026-10-11"); // date.year is a u16, date.month a u8
//
// // Compiled at run time, for a pattern only known then.
// user_pattern := "[a-z]+";
// re, error := Regex.compile(user_pattern);
// assert(error.kind == .NONE);
// defer Regex.free(*re);
// words := Regex.find_all(*re, "one two");
// defer array_free(words);
// assert(words.count == 2 && words[1].text == "two");
// ```
//
// Matching takes time linear in the text for every pattern: there are no backreferences and no
// look-around, and the engines are automata, never an exponential backtracker.
//
// Credits: the syntax and matching rules follow Rust's regex crate by Andrew Gallant and the
// Rust Project developers (MIT OR Apache-2.0, https://github.com/rust-lang/regex).
// The Unicode tables in `unicode_data.jai` are generated from the Unicode Character Database; its
// license is `LICENSE-unicode.txt` in this folder.

// Pattern flags, also settable inside the pattern: (?i) (?m) (?s) (?U) (?x) (?R) (?-u).
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// options: Regex.Regex_Options;
// options.case_insensitive = true;
// re, error := Regex.compile("hello", options);
// assert(error.kind == .NONE && Regex.is_match(*re, "Say HELLO"));
// Regex.free(*re);
// ```
Regex_Options :: struct {
    case_insensitive: bool; // i: letters match either case (Unicode simple case folding)
    multi_line: bool; // m: ^ and $ match at line breaks, not just the ends of the text
    dot_all: bool; // s: . also matches \n
    swap_greed: bool; // U: x* is lazy and x*? greedy
    ignore_space: bool; // x: whitespace is ignored and # starts a comment
    crlf: bool; // R: with m, \r\n also ends a line, and . does not match \r
    unicode := true; // u: classes and \b are Unicode-aware; off, they are ASCII and match bytes
}

// A compiled pattern from [compile]. Free it with [free].
//
// Plain copies of the struct share the compiled program and the search cache, which is not safe to
// use from two threads at once: give each thread its own [copy].
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("(?<word>[a-z]+)-([0-9]+)");
// defer Regex.free(*re);
// assert(re.group_count == 2 && re.names[1] == "word" && re.names[2] == "");
// ```
Regex :: struct {
    pattern: string;
    group_count: int; // capture groups, not counting group 0 (the whole match)
    names: [] string; // names[i] is group i's name, or ""
    engine: *Engine;
}

// What was wrong with a pattern.
Regex_Error_Kind :: enum u8 {
    NONE;
    SYNTAX; // the pattern is not valid
    UNSUPPORTED; // valid in other engines but not here: look-around and backreferences
    TOO_LARGE; // the pattern nests too deeply, repeats too many times or compiles to too large a program
}

// Why a pattern did not compile, from [compile]. `kind` is `.NONE` on success. It owns nothing:
// `message` lives in temporary storage until the next reset.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// _, error := Regex.compile("ab(c");
// assert(error.kind == .SYNTAX && error.offset == 2);
// ```
Regex_Error :: struct {
    kind: Regex_Error_Kind;
    message: string; // `unclosed group: expected `)``
    offset: int; // byte offset in the pattern where the problem is
}

// One line describing `error`.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// _, error := Regex.compile("ab(c");
// assert(Regex.error_text(error).count > 0);
// ```
error_text :: (error: Regex_Error) -> string {
    if error.kind == .NONE return "no error";

    return tprint("% at byte %", error.message, error.offset);
}

// One match: its byte range and a view of the matched text, from [find] or [find_all].
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("o+");
// defer Regex.free(*re);
// match, _ := Regex.find(*re, "foo");
// assert(match.start == 1 && match.end == 3 && match.text == "oo");
// ```
Regex_Match :: struct {
    start: int;
    end: int;
    text: string; // the matched text, a view into the searched string
}

// Where each group matched, from [captures] or [captures_all]. Group 0 is the whole match; a group
// that did not take part has start -1. Read it with [group] and [span].
//
// `slots` is allocated with the context allocator: free it with `array_free(caps.slots)`. The
// strings point into the searched text and the regex.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("(a)|(b)");
// defer Regex.free(*re);
// caps, _ := Regex.captures(*re, "b");
// defer array_free(caps.slots);
// assert(caps.slots.count == 6 && caps.slots[2] == -1); // group 1 did not take part
// ```
Regex_Captures :: struct {
    text: string; // the whole searched string
    slots: [] int; // start and end of each group, in pairs
    names: [] string;
}

// Compiles `pattern`. If it is not valid, the regex is empty and the error says where it went
// wrong; there is nothing to free. Free a valid regex with [free].
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, error := Regex.compile("[a-z]+[0-9]");
// assert(error.kind == .NONE);
// Regex.free(*re);
//
// _, error = Regex.compile("(unclosed");
// assert(error.kind == .SYNTAX && error.message.count > 0);
// ```
//
// - pattern: the regular expression.
// - options: flags such as case-insensitive matching.
compile :: (pattern: string, options := Regex_Options.{}) -> Regex, Regex_Error {
    re: Regex;
    engine, ok, error := build_engine(pattern, options);

    if !ok return .{}, error;

    re.pattern = pattern;

    re.engine = engine;
    re.group_count = engine.program.slot_count / 2 - 1;
    re.names = engine.program.names;

    return re, .{};
}

// A copy for another thread: it shares the compiled pattern (parse, programs and one-pass table) with `re` and has a search
// cache of its own, so it costs far less than a second [compile]. Free it with [free], like any other regex.
//
// Copy before the threads start, or from the thread that owns `re`: `re` must not be freed while `copy` runs. After that,
// the regexes can be freed in any order and on any thread; the shared part goes with the last one. Memory for the copy and its
// cache comes from `context.allocator`, so free it with the same allocator.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("[0-9]+");
// other := Regex.copy(*re);
// Regex.free(*re); // the copy keeps the pattern alive
// assert(Regex.is_match(*other, "room 101"));
// Regex.free(*other);
// ```
copy :: (re: *Regex) -> Regex {
    result := re.*;
    if !re.engine return result;

    origin := re.engine;
    if origin.origin origin = origin.origin;

    assert(origin.refs > 0 && !origin.frozen, "Regex.copy: the regex was freed or is not from compile");
    atomic_increment(*origin.refs);

    result.engine = copy_engine(origin);

    return result;
}

// Releases everything [compile] allocated for the regex: the parsed pattern, both programs and the search tables. For a regex
// made by [copy], that is its own search cache, and the pattern goes when the last regex sharing it is freed.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, error := Regex.compile("a+b");
// assert(error.kind == .NONE && Regex.is_match(*re, "caab"));
// Regex.free(*re);
// assert(re.engine == null);
// ```
free :: (re: *Regex) {
    if !re.engine return;

    engine := re.engine;

    dfa_free(*engine.forward);
    dfa_free(*engine.backward);
    re.engine = null;

    origin := engine;

    if engine.origin {
        origin = engine.origin;
        free(engine);
    }

    // The shared part goes with the last regex that uses it.
    if !atomic_decrement(*origin.refs) return;

    onepass_free(*origin.onepass);

    // A compiled engine lives in its own pool, the engine itself included.
    if origin.pool {
        pool := origin.pool;

        Memory_Pool.release(pool);
        free(pool);
    }
}

// Whether captures for this pattern are found in a single scan, which makes [captures] faster.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("(a)(b)");
// assert(Regex.is_one_pass(*re));
// Regex.free(*re);
// ```
is_one_pass :: (re: *Regex) -> bool {
    return re.engine.onepass.ok;
}

// [is_one_pass] for a static pattern.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Pair :: Regex.Static("(a)(b)");
//
// assert(Regex.is_one_pass(Pair));
// ```
is_one_pass :: ($R: Type) -> bool #modify {
    return is_static(R);
} {
    engine := use_static_engine(R.pattern, false);
    return engine.onepass.ok;
}

// Whether the pattern matches anywhere in `text`, starting at or after byte `start`.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("[0-9]+");
// assert(Regex.is_match(*re, "room 101"));
// assert(!Regex.is_match(*re, "no digits"));
// Regex.free(*re);
// ```
is_match :: (re: *Regex, text: string, start := 0) -> bool {
    _, end := find_span(re.engine, text, start, earliest = true);
    return end >= 0;
}

// The leftmost match at or after byte `start`.
//
// - start: the byte offset to begin at. Anchors and `\b` still see the text before it.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("[0-9]+");
// match, found := Regex.find(*re, "room 101, floor 3");
// assert(found && match.text == "101" && match.start == 5);
// Regex.free(*re);
// ```
find :: (re: *Regex, text: string, start := 0) -> Regex_Match, bool {
    s, e := find_span(re.engine, text, start);
    if e < 0 return .{}, false;
    return .{ s, e, slice(text, s, e - s) }, true;
}

// Every match, left to right, not overlapping. An empty match right where the previous match
// ended is skipped, and in Unicode mode empty matches never split a UTF-8 sequence.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("[0-9]+");
// matches := Regex.find_all(*re, "room 101, floor 3");
// assert(matches.count == 2 && matches[1].text == "3");
// array_free(matches);
// Regex.free(*re);
// ```
find_all :: (re: *Regex, text: string) -> [..] Regex_Match {
    out: [..] Regex_Match;
    for_matches(re.engine, text, #code array_add(*out, .{ s, e, slice(text, s, e - s) }));
    return out;
}

// The leftmost match at or after `start`, with where each group matched. Read the groups with
// [group] and [span], and free the result's `slots` with `array_free`.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("(?<key>[a-z]+)=(?<value>[0-9]+)");
// caps, found := Regex.captures(*re, "retries=3");
// defer array_free(caps.slots);
// assert(found);
// key, _ := Regex.group(caps, "key");
// assert(key == "retries");
// Regex.free(*re);
// ```
//
// Each match allocates its `slots`. When a result is only needed until the next one, as with lines
// of a log, pass `temp` and reset temporary storage instead of freeing: allocating is then cheap.
//
// ```jai
// #import "Basic";
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("^(\\w+) (\\d{3}) ([0-9]+)ms$");
// failed := 0;
//
// for line: string.["GET 200 12ms", "PUT 503 40ms", "GET 500 7ms"] {
//     mark := get_temporary_storage_mark();
//     caps, found := Regex.captures(*re, line,, temp);
//     if found {
//         status, _ := Regex.group(caps, 2);
//         if status[0] == #char "5" failed += 1;
//     }
//
//     set_temporary_storage_mark(mark);
// }
//
// assert(failed == 2);
// Regex.free(*re);
// ```
captures :: (re: *Regex, text: string, start := 0) -> Regex_Captures, bool {
    return first_captures(re.engine, text, start);
}

// [captures] for every match, as [find_all] finds them. Free each element's `slots` and then the
// array.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("([a-z])=([0-9])");
// all := Regex.captures_all(*re, "a=1, b=2");
// assert(all.count == 2);
// value, _ := Regex.group(all[1], 2);
// assert(value == "2");
// for all array_free(it.slots);
// array_free(all);
// Regex.free(*re);
// ```
captures_all :: (re: *Regex, text: string) -> [..] Regex_Captures {
    out: [..] Regex_Captures;
    for_matches(re.engine, text, #code array_add(*out, captures_of(engine, text, s, e)));
    return out;
}

// Group `index`'s text, and whether it took part in the match. Group 0 is the whole match.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("(a)(x)?");
// caps, _ := Regex.captures(*re, "ab");
// defer array_free(caps.slots);
// first, took_part := Regex.group(caps, 1);
// assert(took_part && first == "a");
// _, took_part = Regex.group(caps, 2);
// assert(!took_part);
// Regex.free(*re);
// ```
group :: (caps: Regex_Captures, index: int) -> string, bool {
    if index < 0 || index >= caps.slots.count / 2 return "", false;

    s := caps.slots[2 * index];
    e := caps.slots[2 * index + 1];

    if s < 0 return "", false;

    return slice(caps.text, s, e - s), true;
}

// The text of the group called `name`, and whether it took part in the match. A name the pattern
// does not have gives `"", false`.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("(?<user>[a-z]+)@");
// defer Regex.free(*re);
// caps, _ := Regex.captures(*re, "ada@example");
// defer array_free(caps.slots);
// user, found := Regex.group(caps, "user");
// assert(found && user == "ada");
// _, found = Regex.group(caps, "host");
// assert(!found);
// ```
group :: (caps: Regex_Captures, name: string) -> string, bool {
    for caps.names if it.count && it == name return group(caps, it_index);
    return "", false;
}

// Group `index`'s byte range, or -1, -1.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("b+");
// caps, _ := Regex.captures(*re, "abbc");
// defer array_free(caps.slots);
// start, end := Regex.span(caps, 0);
// assert(start == 1 && end == 3);
// Regex.free(*re);
// ```
span :: (caps: Regex_Captures, index: int) -> start: int, end: int {
    if index < 0 || index >= caps.slots.count / 2 return -1, -1;
    return caps.slots[2 * index], caps.slots[2 * index + 1];
}

// Returns a copy of `text` with the first `limit` matches replaced (one by default), allocated with
// the context allocator for the caller to free. Text with no match is copied unchanged. In
// `replacement`, `$1` / `${1}` is a group's text, `$name` / `${name}` a named group's, and `$$` a
// dollar sign; a group that did not match (or does not exist) gives "". `$name` takes the longest
// run of letters, digits and `_`, so write `${1}st` rather than `$1st`. See [replace_all].
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("(\\w+)@(\\w+)");
// assert(Regex.replace(*re, "ada@home, bob@work", "$2:$1") == "home:ada, bob@work");
// assert(Regex.replace(*re, "ada@home, bob@work", "$2:$1", 2) == "home:ada, work:bob");
// Regex.free(*re);
// ```
replace :: (re: *Regex, text: string, replacement: string, limit := 1) -> string {
    assert(limit >= 0, "Regex.replace: limit must not be negative");

    return replace_matches(re, text, replacement, limit);
}

// Returns a copy of `text` with every match replaced; `replacement` and the result work as in
// [replace].
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("[0-9]+");
// assert(Regex.replace_all(*re, "a1 b22", "#") == "a# b#");
// Regex.free(*re);
// ```
replace_all :: (re: *Regex, text: string, replacement: string) -> string {
    return replace_matches(re, text, replacement, -1);
}

// The pieces of `text` between matches, as views into `text`, in a new array the caller frees. A
// match at either end gives an empty piece, so `n` matches give `n + 1` pieces.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// re, _ := Regex.compile("\\s*,\\s*");
// parts := Regex.split(*re, "a , b,c");
// assert(parts.count == 3 && parts[1] == "b");
// array_free(parts);
// Regex.free(*re);
// ```
split :: (re: *Regex, text: string) -> [..] string {
    out: [..] string;
    last := 0;

    for_matches(re.engine, text, #code {
        array_add(*out, slice(text, last, s - last));
        last = e;
    });
    array_add(*out, slice(text, last, text.count - last));

    return out;
}

// `text` with every regex metacharacter escaped, so it matches literally. The result is allocated
// with the context allocator; the caller frees it.
//
// ```jai
// Regex :: #import "Extensions/Regex";
//
// assert(Regex.escape("1+1=2?") == "1\\+1=2\\?");
// ```
escape :: (text: string) -> string {
    builder: String_Builder;

    for text {
        c := it;
        if is_meta(c) append(*builder, #char "\\");
        append(*builder, c);
    }

    return builder_to_string(*builder);
}

// A regex compiled while your program compiles: a type, made from a constant pattern.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Date :: Regex.Static("(?<year>[0-9]{4})-(?<month>[0-9]{2})-(?<day>[0-9]{2})");
//
// date, ok := Regex.parse(Date, "2026-10-11"); // a Date.Groups: date.year is a u16
// assert(ok && date.year == 2026 && date.month == 10 && date.day == 11);
// ```
//
// A bad pattern is a compile error, and the automata are built at compile time (big Unicode
// classes excepted: those are built on first use), so searching needs no setup. The procedures
// below take it in place of `*re`; [parse], [parse_into] and [captures_into] only take one of
// these. For a pattern known only at run time, use [compile].
Static :: struct(pattern: string) {

    // The named groups, as typed fields: `[0-9]{4}` is a u16, `-?\d+` an s64, `\d+\.\d+` a
    // float64, `cat|dog` an enum (Groups.Kind for a group named kind) with members CAT and DOG,
    // and anything else a string. Groups that might not take part in a match get a flag in `has`.
    Groups :: struct {
        match: Regex_Match;
        #insert -> string {
            return groups_members(pattern);
        }
    }

    #insert -> string {
        return check_pattern(pattern);
    }
}

// Whether the static pattern matches anywhere in `text`.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Digits :: Regex.Static("[0-9]+");
//
// assert(Regex.is_match(Digits, "room 101"));
// ```
is_match :: ($R: Type, text: string, start := 0) -> bool #modify {
    return is_static(R);
} {
    re := use_static_regex(R.pattern);
    return is_match(*re, text, start);
}

// The leftmost match of the static pattern at or after `start`.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Digits :: Regex.Static("[0-9]+");
//
// match, found := Regex.find(Digits, "room 101");
// assert(found && match.text == "101");
// ```
find :: ($R: Type, text: string, start := 0) -> Regex_Match, bool #modify {
    return is_static(R);
} {
    re := use_static_regex(R.pattern);
    match, ok := find(*re, text, start);
    return match, ok;
}

// Every match of the static pattern, as [find_all] does for a [Regex].
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Digits :: Regex.Static("[0-9]+");
//
// assert(Regex.find_all(Digits, "1 22 333").count == 3);
// ```
find_all :: ($R: Type, text: string) -> [..] Regex_Match #modify {
    return is_static(R);
} {
    re := use_static_regex(R.pattern);
    return find_all(*re, text);
}

// The leftmost match at or after `start`, with its named groups parsed. False if there is no
// match, or a number does not fit its field.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Pair :: Regex.Static("(?<key>[a-z]+)=(?<value>[0-9]+)");
//
// pair, ok := Regex.captures(Pair, "  retries=3");
// assert(ok && pair.key == "retries" && pair.value == 3);
// ```
captures :: ($R: Type, text: string, start := 0) -> R.Groups, bool #modify {
    return is_static(R);
} {
    out: R.Groups;
    engine := use_static_engine(R.pattern, false);
    s, e := find_span(engine, text, start);

    if e < 0 return out, false;

    ok := fill_groups(R, engine, text, s, e, *out);

    return out, ok;
}

// [captures] for every match.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Pair :: Regex.Static("(?<key>[a-z]+)=(?<value>[0-9]+)");
//
// pairs := Regex.captures_all(Pair, "a=1 b=2");
// assert(pairs.count == 2 && pairs[1].key == "b");
// ```
captures_all :: ($R: Type, text: string) -> [..] R.Groups #modify {
    return is_static(R);
} {
    out: [..] R.Groups;

    shared := use_static_engine(R.pattern, false);

    for_matches(shared, text, #code {
        groups: R.Groups;
        if fill_groups(R, engine, text, s, e, *groups) array_add(*out, groups);
    });

    return out;
}

// The whole of `text` against the pattern, with its named groups parsed.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Time :: Regex.Static("(?<hour>[0-9]{2}):(?<minute>[0-9]{2})");
//
// time, ok := Regex.parse(Time, "09:30");
// assert(ok && time.hour == 9 && time.minute == 30);
// _, ok = Regex.parse(Time, "at 09:30");
// assert(!ok);
// ```
parse :: ($R: Type, text: string) -> R.Groups, bool #modify {
    return is_static(R);
} {
    out: R.Groups;
    engine := use_static_engine(R.pattern, true);
    s, e := find_span(engine, text, 0);

    if e < 0 return out, false;

    ok := fill_groups(R, engine, text, s, e, *out);

    return out, ok;
}

// Like parse, into your own struct: each field takes the named group of the same name, and is a
// string, integer, float, bool (`true` / `false`) or enum (a member's name, any case). A field
// with no group or a group with no field is a compile error. False if the text does not match
// or a group's text does not fit its field.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Time :: Regex.Static("(?<hour>[0-9]{2}):(?<minute>[0-9]{2})");
//
// Clock :: struct {
//     hour: int;
//     minute: int;
// }
//
// clock: Clock;
// assert(Regex.parse_into(Time, "09:30", *clock));
// assert(clock.hour == 9 && clock.minute == 30);
// ```
parse_into :: ($R: Type, text: string, out: *$T) -> bool #modify {
    return is_static(R);
} {
    engine := use_static_engine(R.pattern, true);
    s, e := find_span(engine, text, 0);
    if e < 0 return false;
    return fill_struct(R.pattern, engine, text, s, e, out);
}

// Like [captures], into your own struct (see [parse_into]).
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Time :: Regex.Static("(?<hour>[0-9]{2}):(?<minute>[0-9]{2})");
//
// Clock :: struct {
//     hour: int;
//     minute: int;
// }
//
// clock: Clock;
// assert(Regex.captures_into(Time, "meet at 09:30", *clock));
// assert(clock.minute == 30);
// ```
captures_into :: ($R: Type, text: string, out: *$T, start := 0) -> bool #modify {
    return is_static(R);
} {
    engine := use_static_engine(R.pattern, false);
    s, e := find_span(engine, text, start);
    if e < 0 return false;
    return fill_struct(R.pattern, engine, text, s, e, out);
}

// Replaces the first `limit` matches of the static pattern; `replacement` works as for a [Regex].
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Digits :: Regex.Static("[0-9]+");
//
// assert(Regex.replace(Digits, "1 2", "#") == "# 2");
// assert(Regex.replace(Digits, "1 2 3", "#", 2) == "# # 3");
// ```
replace :: ($R: Type, text: string, replacement: string, limit := 1) -> string #modify {
    return is_static(R);
} {
    re := use_static_regex(R.pattern);
    return replace(*re, text, replacement, limit);
}

// Replaces every match of the static pattern.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Digits :: Regex.Static("[0-9]+");
//
// assert(Regex.replace_all(Digits, "1 2", "#") == "# #");
// ```
replace_all :: ($R: Type, text: string, replacement: string) -> string #modify {
    return is_static(R);
} {
    re := use_static_regex(R.pattern);
    return replace_all(*re, text, replacement);
}

// The pieces of `text` between matches of the static pattern.
//
// ```jai
// Regex :: #import "Extensions/Regex";
// Comma :: Regex.Static(",");
//
// assert(Regex.split(Comma, "a,b,c").count == 3);
// ```
split :: ($R: Type, text: string) -> [..] string #modify {
    return is_static(R);
} {
    re := use_static_regex(R.pattern);
    return split(*re, text);
}

#scope_module

// Replaces the first `limit` matches, or all of them when `limit` is negative.
replace_matches :: (re: *Regex, text: string, replacement: string, limit: int) -> string {
    builder: String_Builder;
    last := 0;
    count := 0;
    literal := find_index_from_left(replacement, #char "$") < 0;

    for_matches(re.engine, text, #code {
        if limit >= 0 && count >= limit break;

        append(*builder, slice(text, last, s - last));

        if literal {
            append(*builder, replacement);
        } else {
            caps := captures_of(engine, text, s, e);
            expand_replacement(*builder, caps, replacement);
            array_free(caps.slots);
        }

        last = e;
        count += 1;
    });
    append(*builder, slice(text, last, text.count - last));

    return builder_to_string(*builder);
}

// The engine of a static pattern, until the end of the caller's scope.
use_static_engine :: ($pattern: string, $full: bool) -> *Engine #expand {
    engine := static_engine_of(pattern, full);
    `defer return_engine(engine);

    return engine;
}

// [use_static_engine] as a [Regex].
use_static_regex :: ($pattern: string) -> Regex #expand {
    re: Regex;
    re.pattern = pattern;
    re.engine = static_engine_of(pattern, false);
    `defer return_engine(re.engine);
    re.group_count = re.engine.program.slot_count / 2 - 1;
    re.names = re.engine.program.names;

    return re;
}

// The engine built at compile time, in the program's constant data, or one that nothing else uses until [return_engine].
static_engine_of :: ($pattern: string, $full: bool) -> *Engine {
    ENGINE :: #run static_engine(pattern, full);
    #if ENGINE.frozen {
        return *ENGINE;
    } else {
        // Too many states to store: build the DFAs lazily, as searches need them.
        SOURCE :: #run full_pattern(pattern, full);
        return borrow_engine(SOURCE);
    }
}

// The engines of one static pattern. A search changes its engine, so each search has one to itself; there are as many as
// ever searched at the same time.
Static_Engines :: struct {
    built: s32; // see `begin_once`
    origin: *Engine; // the first one, whose programs the others share
    idle: *Engine; // those not in use, linked by `next_idle`
}

static_engines: Table(string, *Static_Engines);
static_engines_lock: s32; // guards the table and every `idle` list; held for a few instructions at a time

lock_static_engines :: () #expand {
    while true {
        won, _ := compare_and_swap(*static_engines_lock, cast(s32) 0, cast(s32) 1);
        if won break;
    }

    `defer atomic_write(*static_engines_lock, cast(s32) 0);
}

// An engine for a static pattern that nothing else uses until [return_engine].
borrow_engine :: (pattern: string) -> *Engine {
    // The engines outlive the call that first needed them, and so its allocator.
    push_allocator(context.default_allocator);

    engines, idle := take_idle_engine(pattern);
    if idle return idle;

    if begin_once(*engines.built) {
        engines.origin, _, _ = build_engine(pattern, .{});
        engines.origin.owner = engines;
        finish_once(*engines.built);

        return engines.origin;
    }

    atomic_increment(*engines.origin.refs);
    engine := copy_engine(engines.origin);
    engine.owner = engines;

    return engine;
}

take_idle_engine :: (pattern: string) -> *Static_Engines, *Engine {
    lock_static_engines();

    found, engines := table_find(*static_engines, pattern);

    if !found {
        engines = New(Static_Engines);
        table_add(*static_engines, pattern, engines);
    }

    engine := engines.idle;
    if engine engines.idle = engine.next_idle;

    return engines, engine;
}

return_engine :: (engine: *Engine) {
    // A finished engine never changes, so everyone uses the same one.
    if engine.frozen return;

    lock_static_engines();

    engine.next_idle = engine.owner.idle;
    engine.owner.idle = engine;
}

fill_groups :: ($R: Type, engine: *Engine, text: string, s: int, e: int, out: *R.Groups) -> bool {
    out.match = .{ s, e, slice(text, s, e - s) };
    slots := NewArray(engine.program.slot_count, int,, temp);

    fill_slots(engine, text, s, e, slots);

    #insert -> string {
        return groups_fill(R.pattern);
    }

    return true;
}

fill_struct :: ($pattern: string, engine: *Engine, text: string, s: int, e: int, out: *$T) -> bool {
    slots := NewArray(engine.program.slot_count, int,, temp);

    fill_slots(engine, text, s, e, slots);

    #insert -> string {
        return into_fill(pattern, T);
    }

    return true;
}

#import "Basic";
#import "Atomics";
#import "String";
#import "Hash_Table";
#import "Compiler";
Byte_Search :: #import "Extensions/Text";
Text :: #import "Extensions/Text";
Memory_Pool :: #import "Pool";
#import "Bit_Operations";

#load "unicode.jai";
#load "syntax.jai";
#load "program.jai";
#load "nfa.jai";
#load "onepass.jai";
#load "literals.jai";
#load "dfa.jai";
#load "search.jai";
#load "generate.jai";
