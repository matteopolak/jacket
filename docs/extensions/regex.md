# Regex

`Extensions/Regex` matches regular expressions with the syntax and rules of Rust's `regex` crate: full Unicode, linear-time matching, no backreferences or look-around. Compile a pattern at run time with `Regex.compile`, or while the program compiles with `Regex.Static`, which turns named groups into typed fields.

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

`benchmarks/compare/regex` runs the same patterns over generated ASCII text: a log parse with captures, a log filter without, email and URL extraction, and searches for names and `[a-zA-Z]+ing`. `jacket_static` is `Regex.Static`, `jacket` is `Regex.compile`. Jacket's DFA skips to where a match can start; Uniform runs its NFA over every byte and Rematch backtracks from every start. Compiling a pattern is where the others tie or win. See [library comparisons](../maintainers/tools/library-comparisons.md). `benches/features.jai` in the same folder runs what only Jacket can: Unicode scripts (`\p{Greek}`), `\b`, case-insensitive literals and typed captures, each as `jacket_static` and `jacket`.

The native engines run the same workloads through C-ABI shims in `benchmarks/compare/regex/native` (Rust regex and its dense DFA, RE2, PCRE2, CTRE and Hyperscan), bound from `benches/native-<library>.jai`. `native/build.py` builds them: the Rust crates from `Cargo.lock`, and CTRE, RE2 (with Abseil), PCRE2 and Hyperscan (x86_64 only) from the releases pinned in `tools/test-data.toml`, built with cmake and linked into the shim, so a copy installed on the machine is never used. It stops and says what to install when a tool (git, cmake, pkg-config, ragel for Hyperscan) is missing. Each shim finds the same counts as Jacket or the run stops. They differ in what they match: RE2, CTRE and Hyperscan's `\w` and `\b` are ASCII, the Rust DFA has no captures or Unicode `\b`, and Hyperscan has no captures, so its `log_parse` is a match test. CTRE compiles its patterns with the C++ build, so it has no `compile_email`. The shims are our code and run outside the sandbox that holds the community sources; the Jacket-only workloads (`search_dates`, `search_greek`, `search_words`, `search_nocase`, `search_literal`, `capture_dates`) show `n/a` for every other column.

## Matching

```jai
Regex :: #import "Extensions/Regex";

Date :: Regex.Static("(?<year>[0-9]{4})-(?<month>[0-9]{2})-(?<day>[0-9]{2})");   // bad pattern = compile error
Pet  :: Regex.Static("(?<kind>cat|dog) (?<age>\\d+)");

date, ok := Regex.parse(Date, "2026-10-11");     // Date.Groups; date.year is u16
pet := Regex.captures(Pet, "my dog 7");           // pet.kind == .DOG

re, error := Regex.compile("\\p{Greek}+");       // run time; error.kind is .NONE on success
for Regex.find_all(*re, "abc αβγ δ") print("[%] ", it.text);
Regex.free(*re);
```

Both kinds support `is_match`, `find`, `find_all`, `captures`, `replace` (`$1`, `${name}`, `$$`; `limit` defaults to 1), `replace_all`, `split` and `escape`. `Static` adds `parse` and `parse_into`; `parse` requires the whole text to match.

Results are views into the text. Arrays and replaced strings use `context.allocator`. Matching is leftmost-first, like Rust and Perl, and a group inside a repetition keeps its last iteration. A bad pattern gives a `Regex_Error` with a `kind` (`.SYNTAX`, `.UNSUPPORTED` for look-around and backreferences, `.TOO_LARGE`), a message and a byte offset; it owns nothing, and `error_text` renders it.

## Typed groups

A `Static` pattern's `R.Groups` type has one field per named group, typed by what the group can match:

- digits: the smallest integer type that fits,
- digits, `.`, digits: `float64`,
- an alternation of 2 to 64 words: an enum named after the group (`kind` becomes `Kind`),
- anything else: `string`.

A number that does not fit makes the call return `false`. Optional groups set a `bool` in `has`. In `parse_into`, struct fields that do not match the groups are a compile error.

## Options and limits

`Regex_Options` apply to run-time patterns: `case_insensitive`, `multi_line`, `dot_all`, `swap_greed`, `ignore_space`, `crlf` and `unicode` (on by default). Inline flags `(?imsxRU-u)` also work.

The limits are `DEFAULT_STATE_LIMIT`, `STATIC_STATE_LIMIT` (256), `ONEPASS_STATE_LIMIT` and `MAX_NESTING` (250).

`Static` builds the engine in a `#run` constant, so a search needs no setup. A `Static` DFA that needs more than `STATIC_STATE_LIMIT` states is built on first use instead; large Unicode classes such as `\w` hit this, and freezing them would add about a second of compile time per pattern.

The module depends on [Text](text.md) and Atomics.

## Threads

Run-time `Regex` values share a mutable DFA cache, so give each thread its own `Regex.copy`. A copy shares the programs and the one-pass table by reference count, but not the DFAs. Tables built on first use (word characters, case folding) are guarded by `begin_once` and shared. Lazily built `Static` engines share a global cache.

## How matching works

- The parser accepts Rust's syntax: nested classes, `\p{..}`, flags and `(?<n>..)`.
- The program is a byte-level NFA, forward and reversed; classes become UTF-8 byte tries.
- A lazy forward DFA finds where a match ends and a reverse DFA where it starts. Captures are then read from that span by the first that applies: a one-pass table, a bounded backtracker, or a Pike VM. Every search costs O(pattern x text).
- In an unanchored start state, a `Byte_Search` call jumps to the next place a match could begin, using rare bytes, byte sets at fixed distances, or a required byte.
- A pattern is one-pass when each byte leaves at most one way forward; it captures in a single table walk. Unicode classes are often not one-pass (`(\w+)\s(\w+)`), while ASCII-only or `(?-u)` versions are. `Regex.is_one_pass` reports it.

## Credits

The syntax and matching rules follow Rust's [regex](https://github.com/rust-lang/regex) crate (MIT OR Apache-2.0). The differential test compares against what regex 1.13.1 matches: `jacket test` builds that crate from the pinned `tools/corpus/regex_rust/Cargo.lock` (it needs `cargo`) and writes the cases to `target/regex-differential/`. The Unicode tables come from the Unicode Character Database; its license is `LICENSE-unicode.txt` in `stdlib/Extensions/Regex/`. See [Third-party material](../third-party.md) for every credit in the repository.
