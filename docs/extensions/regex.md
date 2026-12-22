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

A `Static` pattern's engine is built by a `#run`, so a search has nothing to set up. One whose DFA would need more than `STATIC_STATE_LIMIT` states builds it on first use instead, which large Unicode classes such as `\w` do, since freezing them would add about a second of compile time per pattern.

## Threads

A `Regex` holds a DFA cache that searching writes to, so give each thread its own `Regex.copy`, which shares the compiled programs and the one-pass table by reference count and nothing that changes. Tables built on first use, for word characters and case folding, are guarded by `begin_once` and shared, and the lazily built `Static` engines share a global cache. The module depends on [Text](text.md) and Atomics.

## Inside the engine

The parser takes Rust's syntax, with nested classes, `\p{..}`, flags and `(?<n>..)`, and compiles a byte-level NFA forwards and reversed, classes becoming UTF-8 byte tries. A lazy forward DFA finds where a match ends and a reverse DFA where it starts, and the captures are then read from that span by whichever applies first: a one-pass table, a bounded backtracker or a Pike VM, so every search costs O(pattern × text). Before a match starts, a `Byte_Search` call jumps ahead to the next place one could begin, going by rare bytes, byte sets at fixed distances or a required byte. A pattern is one-pass when each byte leaves at most one way forward, and then captures take a single walk of a table. Unicode classes often aren't, so `(\w+)\s(\w+)` isn't one-pass while its `(?-u)` form is, and `is_one_pass` says which you have.

## Compared with other libraries

| | Regex | Uniform | Rematch |
| --- | --- | --- | --- |
| Engine | lazy DFA, then one-pass, backtracker or Pike VM for captures | Pike VM only (RE2 port) | ECMAScript backtracker |
| Time | linear | linear | exponential worst case |
| Unicode classes | yes | yes | ASCII `\w` |
| Named groups | yes, typed with `Static` | no | yes |
| Find all, replace | yes | no | yes |
| Split | yes | no | no |
| Compile-time patterns | `Regex.Static` | no | no |
| Backreferences, look-around | no | no | yes |
| Match limits, stream input | no | no | yes |

`benchmarks/compare/regex` runs the same patterns over generated ASCII text: a log parse with captures, a log filter without, email and URL extraction, and searches for names and `[a-zA-Z]+ing`, with `jacket_static` as `Regex.Static` and `jacket` as `Regex.compile`. The DFA skips to where a match can start, Uniform runs its NFA over every byte and Rematch backtracks from every start, and compiling a pattern is where the others tie or win. `benches/features.jai` in the same folder runs what only Jacket can (Unicode scripts such as `\p{Greek}`, `\b`, case-insensitive literals and typed captures) both ways.

<!-- bench-results:regex -->
| Workload | jacket_static | jacket | uniform | rematch |
| --- | --- | --- | --- | --- |
| log_parse | 10.7 ms | 10.3 ms 0.96x | 139 ms 13.00x | 46.8 ms 4.37x |
| log_filter | 1.28 ms | 1.25 ms 0.98x | 11.1 ms 8.67x | 58.3 ms 45.65x |
| extract_emails | 393 us | 390 us 0.99x | 127 ms 323.59x | 97.7 ms 248.76x |
| extract_urls | 416 us | 402 us 0.97x | 10.9 ms 26.24x | 18.7 ms 45.02x |
| search_names | 740 us | 744 us 1.01x | 75.2 ms 101.59x | 268 ms 362.24x |
| search_ing | 1.11 ms | 1.17 ms 1.05x | 57.4 ms 51.70x | 86.4 ms 77.74x |
| compile_email | n/a | 5.81 us | 6.87 us | 345 ns |

Time per iteration; the ratio is to jacket_static, lower is faster. Apple M5, 16 GB, macOS 27.2; 2026-12-02; jacket f93816aee; `library_compare.py regex --libraries jacket_static,jacket,uniform,rematch`.
<!-- /bench-results:regex -->

The native engines run the same workloads through C-ABI shims in `benchmarks/compare/regex/native` (Rust regex and its dense DFA, RE2, PCRE2, CTRE and Hyperscan), bound from `benches/native-<library>.jai`. `native/build.py` builds them: the Rust crates from `Cargo.lock`, and CTRE, RE2 (with Abseil), PCRE2 and Hyperscan (x86_64 only) from the releases pinned in `tools/test-data.toml`, built with cmake and linked into the shim, so a copy installed on the machine is never used. It stops and says what to install when a tool (git, cmake, pkg-config, ragel for Hyperscan) is missing. Each shim finds the same counts as Jacket or the run stops. They differ in what they match: RE2, CTRE and Hyperscan's `\w` and `\b` are ASCII, the Rust DFA has no captures or Unicode `\b`, and Hyperscan has no captures, so its `log_parse` is a match test. CTRE compiles its patterns with the C++ build, so it has no `compile_email`. The shims are our code and run outside the sandbox that holds the community sources; the Jacket-only workloads (`search_dates`, `search_greek`, `search_words`, `search_nocase`, `search_literal`, `capture_dates`) show `n/a` for every other column.

## Credits

The syntax and matching rules follow Rust's [regex](https://github.com/rust-lang/regex) crate (MIT OR Apache-2.0). The differential test compares against what regex 1.13.1 matches: `jacket test` builds that crate from the pinned `tools/corpus/regex_rust/Cargo.lock` (it needs `cargo`) and writes the cases to `target/regex-differential/`. The Unicode tables come from the Unicode Character Database, whose licence is `LICENSE-unicode.txt` in `stdlib/Extensions/Regex/`. See [Third-party material](../third-party.md) for every credit in the repository.
