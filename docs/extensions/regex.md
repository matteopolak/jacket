# Regex

`Extensions/Regex` matches regular expressions with the syntax and rules of Rust's `regex` crate. It supports full Unicode and matches in linear time. It has no backreferences or look-around.

You can compile a pattern at run time with `Regex.compile`, or while the program compiles with `Regex.Static`. A `Static` pattern turns its named groups into typed fields.

```jai
Regex :: #import "Extensions/Regex";

Date :: Regex.Static("(?<year>[0-9]{4})-(?<month>[0-9]{2})-(?<day>[0-9]{2})");   // bad pattern = compile error
Pet  :: Regex.Static("(?<kind>cat|dog) (?<age>\\d+)");

date, ok := Regex.parse(Date, "2026-10-11");     // Date.Groups; date.year is u16
pet := Regex.captures(Pet, "my dog 7");           // pet.kind == .DOG

re, compiled, error := Regex.compile("\\p{Greek}+");       // run time
for Regex.find_all(*re, "abc αβγ δ") print("[%] ", it.text);
Regex.free_regex(*re);
```

## Matching

Run-time and `Static` patterns both support `is_match`, `find`, `find_all`, `captures`, `replace` (`$1`, `${name}`, `$$`), `split` and `escape`. `Static` adds `parse` and `parse_into`. `parse` requires the whole text to match.

Results are views into the text. Arrays and replaced strings use `context.allocator`.

Matching is leftmost-first, like Rust and Perl. A group inside a repetition keeps its last iteration. A bad pattern gives an error with a byte offset.

## Typed groups

A `Static` pattern's `R.Groups` type has one field per named group. The field type comes from what the group can match:

- Digits give the smallest integer type that fits.
- Digits, `.`, digits give `float64`.
- An alternation of 2 to 64 words gives an enum named after the group (`kind` becomes `Kind`).
- Anything else gives `string`.

A number that does not fit makes the call return `false`. Optional groups set a `bool` in `has`. In `parse_into`, a mismatch between struct fields and groups is a compile error.

## Options and limits

`Options` apply to run-time patterns: `case_insensitive`, `multi_line`, `dot_all`, `swap_greed`, `ignore_space`, `crlf` and `unicode` (on by default). Inline flags `(?imsxRU-u)` also work.

The limits are `DEFAULT_STATE_LIMIT`, `STATIC_STATE_LIMIT` (256), `ONEPASS_STATE_LIMIT` and `MAX_NESTING` (250).

`Static` builds the engine in a `#run` constant, so a search needs no setup. If a `Static` pattern's DFA needs more than `STATIC_STATE_LIMIT` states, the engine is built on first use instead. Large Unicode classes such as `\w` hit this limit. Freezing them would add about a second of compile time per pattern.

The module depends on [Byte_Search](byte-search.md) and Atomics.

## Threads

Run-time `Regex` values share a mutable DFA cache. Give each thread its own copy with `Regex.clone`. A clone shares the programs and the one-pass table by reference count, but not the DFAs.

Tables built on first use (word characters, case folding) are guarded by `begin_once` and shared by all threads. Lazily built `Static` engines share a global cache.

## How matching works

- The parser accepts Rust's syntax: nested classes, `\p{..}`, flags and `(?<n>..)`.
- The program is a byte-level NFA, forward and reversed. Classes become UTF-8 byte tries.
- A lazy forward DFA finds where a match ends, and a reverse DFA finds where it starts.
- Captures are read from the found span. The engine uses the first of these that applies: a one-pass table, a bounded backtracker, or a Pike VM.
- Every search costs O(pattern x text).
- In an unanchored start state, a `Byte_Search` call jumps to the next place a match could begin. It uses rare bytes, byte sets at fixed distances, or a required byte.
- A pattern is one-pass when each byte leaves at most one way forward. One-pass patterns capture in a single table walk. Unicode classes are often not one-pass, as in `(\w+)\s(\w+)`. ASCII-only or `(?-u)` versions are. `Regex.is_one_pass` reports it.

## Comparing with other libraries

`benchmarks/compare/regex/benches/regex.jai` runs the same patterns over generated ASCII text with Jacket (run-time and `Static`), Uniform and Rematch. Run it with `tools/bench/library_compare.py regex` (see [library comparisons](../tools/library-comparisons.md)). Uniform is an RE2 port with only a Pike VM. Rematch is an ECMAScript backtracker.

The cases are a log parse with captures, a log filter without captures, extracting emails and URLs, and searching names and `[a-zA-Z]+ing`. Times are relative to `Static`.

The gap comes from the engine. Uniform runs its NFA over every byte, and Rematch backtracks from every start. Jacket's DFA skips to where a match can start. Run-time and `Static` are level except in capture-heavy work. Compiling a pattern is where the others tie or win.

Rematch has backreferences, look-around, match limits and stream input, which Jacket does not. Jacket has Unicode classes, linear time, split, typed groups and compile-time patterns. Uniform has no named groups, find-all or replace.

## Changing it

The sources are in `stdlib/Extensions/Regex/` (`syntax.jai`, `program.jai`, `search.jai`, `onepass.jai`, `nfa.jai`, `dfa.jai`, `generate.jai`). Tests are in `stdlib/Extensions/Regex/tests/`.

- Syntax: edit `parse_*` in `syntax.jai`. Add cases to `tests/matching.jai` and to the corpus generator's atoms.
- New look-around assertion: add it to `Look`, then to `look_holds` (`nfa.jai`), `look_holds_between` (`dfa.jai`) and `compute_byte_classes`.
- Type inference: `infer_kind`, `number_shape`, `groups_members`, `groups_fill`, `into_fill` in `generate.jai`. The emitted code is plain Jai text. Print it to debug.
- One-pass rules: `explore` and `fill_state`. Never accept a conflicting pattern. A wrong table shows up in the differential test or the `fill_slots` assert.
- Skips: `dfa_skip` and its constants. A skip may only move to positions where no match can start. If unsure, return `state = UNKNOWN`.
- Keep `tests/differential.jai` passing (`tests/data/differential_cases.jai`). Set `DEFAULT_STATE_LIMIT` to 3 temporarily to force the Pike VM.
- Regenerate the corpus with `tools/corpus/gen_regex_corpus.py` (see `--help`). Unicode data is described in [Regex Unicode tables](../tools/regex-unicode-tables.md).
