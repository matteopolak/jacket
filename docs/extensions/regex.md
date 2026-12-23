# Regex

`Extensions/Regex` matches regular expressions with the syntax and rules of Rust's `regex` crate: full Unicode, time linear in the text for every pattern, and so no backreferences and no look-around. A pattern can be compiled when the program runs, with `Regex.compile`, or while it compiles, with `Regex.Static`, in which case a bad pattern is a compile error and named groups become typed fields.

```jai
#import "Basic";
Regex :: #import "Extensions/Regex";

LOG :: #string END
GET /a 200 12ms
POST /b 500 340ms
GET /c 404 3ms
END

Line :: Regex.Static("(?<method>GET|POST) (?<path>\\S+) (?<status>\\d{3}) (?<ms>\\d+)ms");

main :: () {
    re, error := Regex.compile("\\d+ms", .{ multi_line = true });
    assert(error.kind == .NONE);
    defer Regex.free(*re);

    print("%\n", Regex.is_match(*re, LOG));
    first, found := Regex.find(*re, LOG);
    print("% % %\n", found, first.text, first.start);

    for Regex.captures_all(Line, LOG) {
        if it.status >= 400 print("% % % %ms\n", it.method, it.path, it.status, it.ms);
    }

    words, _ := Regex.compile("\\p{Greek}+");
    defer Regex.free(*words);
    for Regex.find_all(*words, "abc αβγ δ") print("[%] ", it.text);
    print("\n");

    name, _ := Regex.compile("(?<last>\\w+), (?<first>\\w+)");
    defer Regex.free(*name);
    print("%\n", Regex.replace(*name, "Lovelace, Ada; Hopper, Grace", "$first $last",, temp));
    print("%\n", Regex.replace_all(*name, "Lovelace, Ada; Hopper, Grace", "${first} ${last}",, temp));

    comma, _ := Regex.compile("\\s*,\\s*");
    print("%\n", Regex.split(*comma, "a , b,c",, temp));
    print("%\n", Regex.escape("a+b (c)",, temp));

    caps, ok := Regex.captures(*name, "Turing, Alan");
    last, has := Regex.group(caps, "last");
    start, end := Regex.span(caps, 1);
    print("% % % %-%\n", ok, last, has, start, end);
}
```

```text
true
true 12ms 11
POST /b 500 340ms
GET /c 404 3ms
[αβγ] [δ] 
Ada Lovelace; Hopper, Grace
Ada Lovelace; Grace Hopper
["a", "b", "c"]
a\+b \(c\)
true Turing true 0-6
```

Both kinds of pattern have `is_match`, `find`, `find_all`, `captures`, `captures_all`, `replace` and `replace_all` (with `$1`, `${name}` and `$$`; `replace` changes one match unless you pass `limit`), `split` and `escape`. Matches are views into the text you searched, while arrays and replaced strings come from `context.allocator`. Matching is leftmost-first, as in Rust and Perl, and a group inside a repetition keeps what it matched last. A `Regex` from `compile` is freed with `free`.

## Typed groups

`Static` also has `parse` and `parse_into`, where `parse` requires the whole text to match, and each pattern has a struct `R.Groups` with a field for each named group, typed by what the group can match:

| The group matches | The field is |
| --- | --- |
| digits | the smallest integer type that fits |
| digits, a `.`, digits | `float64` |
| one of 2 to 64 words | an enum named after the group (`kind` gives `Kind`) |
| anything else | `string` |

```jai
#import "Basic";
Regex :: #import "Extensions/Regex";

Date :: Regex.Static("(?<year>\\d{4})-(?<month>\\d{2})-(?<day>\\d{2})(?: (?<zone>UTC|local))?");
Price :: Regex.Static("(?<item>\\w+) (?<price>\\d+\\.\\d+)");
Pet   :: Regex.Static("(?<kind>cat|dog) (?<age>\\d+)");

main :: () {
    date, ok := Regex.parse(Date, "2026-10-11 UTC");
    print("% % % % % %\n", ok, date.year, type_of(date.year), type_of(date.month), date.zone, date.has.zone);
    other, ok2 := Regex.parse(Date, "2026-10-11");
    print("% %\n", ok2, other.has.zone);
    big, ok3 := Regex.parse(Date, "99999-10-11");
    print("%\n", ok3);
    p, _ := Regex.captures(Price, "tea 2.50");
    print("% % %\n", p.item, p.price, type_of(p.price));
    Parts :: struct { year: int; month: int; day: int; zone: string; }
    parts: Parts;
    print("% %\n", Regex.parse_into(Date, "2026-10-11", *parts), parts);

    pet, _ := Regex.captures(Pet, "my dog 7");
    print("% %\n", pet.kind, pet.age);

    for string.["a(b", "(?=x)"] {
        _, error := Regex.compile(it);
        print("%\n", Regex.error_text(error));
    }
}
```

```text
true 2026 u16 u8 UTC true
true false
false
tea 2.5 float64
true {2026, 10, 11, ""}
DOG 7
unclosed group: expected `)` at byte 1
look-around is not supported: matching runs in linear time at byte 0
```

A number that doesn't fit its field makes the call return `false`, an optional group has a `bool` of its own in `has`, and a struct given to `parse_into` whose fields don't match the groups is a compile error.

## Errors and options

A `Regex_Error` has a `kind` (`.NONE`, `.SYNTAX`, `.UNSUPPORTED` for what only a backtracking engine could do, or `.TOO_LARGE` for a pattern that nests too deeply, repeats too much or compiles to too large a program), a `message` and a byte `offset`. It owns nothing.

`compile` takes `Regex_Options`: `case_insensitive`, `multi_line`, `dot_all`, `swap_greed`, `ignore_space`, `crlf` and `unicode`, which is on by default and makes classes and `\b` follow Unicode. The inline flags `(?imsxRU-u)` set the same things. The limits are `DEFAULT_STATE_LIMIT`, `STATIC_STATE_LIMIT` (256), `ONEPASS_STATE_LIMIT` and `MAX_NESTING` (250).

A `Static` pattern's engine is built by a `#run`, so a search has nothing to set up. One whose DFA would need more than `STATIC_STATE_LIMIT` states builds it on first use instead, which large Unicode classes such as `\w` do, since freezing them would slow every compile.

## Threads

A `Regex` holds a DFA cache that searching writes to, so give each thread its own `Regex.copy`, which shares the compiled programs and the one-pass table by reference count and nothing that changes. Tables built on first use, for word characters and case folding, are guarded by `begin_once` and shared, and the lazily built `Static` engines share a global cache. The module depends on [Text](text.md) and Atomics.

## Inside the engine

The parser takes Rust's syntax, with nested classes, `\p{..}`, flags and `(?<n>..)`, and compiles a byte-level NFA forwards and reversed, classes becoming UTF-8 byte tries. A lazy forward DFA finds where a match ends and a reverse DFA where it starts, and the captures are then read from that span by whichever applies first: a one-pass table, a bounded backtracker or a Pike VM, so every search costs O(pattern × text). Before a match starts, a `Byte_Search` call jumps ahead to the next place one could begin, going by rare bytes, byte sets at fixed distances or a required byte. A pattern is one-pass when each byte leaves at most one way forward, and then captures take a single walk of a table. Unicode classes often aren't, so `(\w+)\s(\w+)` isn't one-pass while its `(?-u)` form is, and `is_one_pass` says which you have.

## Compared with other libraries

| | Regex | Uniform | Rematch |
| --- | --- | --- | --- |
| Engine | lazy DFA, then one-pass, backtracker or Pike VM for captures | Pike VM only (RE2 port) | ECMAScript backtracker |
| Time | linear | linear | exponential worst case |
| Unicode classes | yes | `\p{..}`; `\w` is ASCII | ASCII `\w` |
| Named groups | yes, typed with `Static` | syntax only, captures by index | yes |
| Find all, replace | yes | no | yes |
| Split | yes | no | no |
| Compile-time patterns | `Regex.Static` | no | no |
| Backreferences, look-around | no | no | yes |
| Match limits, stream input | no | no | yes |

`benchmarks/compare/regex` runs the same patterns over generated ASCII text: a log parse with captures, a log filter without, email and URL extraction, and searches for names and `[a-zA-Z]+ing`, with `jacket_static` as `Regex.Static` and `jacket` as `Regex.compile`. The DFA skips to where a match can start, as Uniform does for a pattern that opens with a literal, while Rematch backtracks from every start; compiling a pattern is where Rematch wins. `benches/features.jai` in the same folder times Unicode scripts such as `\p{Greek}`, `\b`, case-insensitive literals and typed captures for Jacket alone, both ways.

<!-- bench-results:regex -->
| Workload | jacket | jacket_static | uniform | rematch | rust | rust_dfa | re2 | pcre2 | ctre | hyperscan |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| log_parse | 1x | 0.846x (0.784 to 0.943) | 11.4x (10.3 to 11.9) | 4.51x (4.19 to 6.5) | 0.345x (0.313 to 0.478) | 0.195x (0.173 to 0.199) | 1.23x (1.12 to 1.44) | 0.222x (0.192 to 0.355) | 4.57x (4.04 to 5.04) | 0.479x (0.431 to 0.65) |
| log_filter | 1x | 1.02x (0.796 to 1.15) | 7.56x (5.69 to 7.79) | 48.3x (45.8 to 50.5) | 0.543x (0.406 to 0.59) | 0.68x (0.466 to 0.689) | 0.887x (0.624 to 0.999) | 0.331x (0.246 to 0.385) | 3.33x (2.49 to 3.6) | 0.786x (0.685 to 1.04) |
| extract_emails | 1x | 0.996x (0.987 to 1.02) | 203x (199 to 269) | 174x (171 to 249) | 0.303x (0.292 to 0.464) | 1.87x (1.82 to 1.9) | 1.88x (1.79 to 1.93) | 3.35x (3.24 to 4.63) | 9.13x (8.69 to 9.39) | 5.58x (5.2 to 6.42) |
| extract_urls | 1x | 1x (0.922 to 1.03) | 20.1x (19.9 to 24.1) | 40.6x (35.4 to 48) | 0.366x (0.326 to 0.386) | 1.34x (1.22 to 1.36) | 1.08x (0.971 to 1.48) | 0.286x (0.254 to 0.453) | 3.85x (3.43 to 3.9) | 1.58x (1.44 to 1.77) |
| search_names | 1x | 0.999x (0.909 to 1.11) | 48x (40.5 to 52.9) | 212x (197 to 278) | 0.125x (0.112 to 0.137) | 0.722x (0.596 to 0.801) | 0.822x (0.628 to 1.08) | 0.751x (0.68 to 0.812) | 1.18x (0.943 to 1.34) | 0.128x (0.0984 to 0.139) |
| search_ing | 1x | 1x (0.964 to 1.03) | 35.9x (35 to 41.6) | 58.3x (56.6 to 71.8) | 0.802x (0.773 to 0.865) | 0.766x (0.745 to 0.775) | 1.03x (1 to 1.11) | 1.19x (1.17 to 1.23) | 4.1x (3.89 to 4.24) | 0.376x (0.362 to 0.45) |
| compile_email | 1x | n/a | 0.816x (0.718 to 0.851) | 0.0444x (0.0375 to 0.0457) | 4.5x (3.78 to 4.91) | 2.18x (1.99 to 2.44) | 0.399x (0.345 to 0.648) | 0.528x (0.455 to 0.576) | n/a | 25.1x (21.6 to 26.4) |

Time as a ratio to jacket, lower is faster: the median of 10 runs, then the lowest and highest. x86_64, Linux 6.18.44-fc-v5705; 2026-12-23; jacket 98997aae0; `library_compare.py regex --libraries jacket,jacket_static,uniform,rematch,rust,rust_dfa,re2,pcre2,ctre,hyperscan --runs 10`.
<!-- /bench-results:regex -->

The benchmark folder also has shims that run the same workloads through engines written in C, C++ and Rust ([how they are built and where they differ](../maintainers/tools/benchmarks.md#regex-engine-shims)).

## Credits

The syntax and matching rules follow Rust's [regex](https://github.com/rust-lang/regex) crate (MIT OR Apache-2.0). The differential test compares against what regex 1.13.1 matches: `jacket test` builds that crate from the pinned `tools/corpus/regex_rust/Cargo.lock` (it needs `cargo`) and writes the cases to `target/regex-differential/`. The Unicode tables come from the Unicode Character Database, whose licence is `LICENSE-unicode.txt` in `stdlib/Extensions/Regex/`. See [Third-party material](../third-party.md) for every credit in the repository.
