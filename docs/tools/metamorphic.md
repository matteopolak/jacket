# Metamorphic tests

`tools/differential/jaic_meta.py` changes a program in a way the language says must not change its result, compiles both, and fails when the results differ. It needs no expected output. It finds bugs that depend on the order declarations are resolved in, and caches that answer from the wrong place.

```sh
PYTHONPATH=tools python3 tools/differential/jaic_meta.py --jaic target/debug/jaic positive negative regressions semantics examples
PYTHONPATH=tools python3 tools/differential/jaic_meta.py --jaic target/debug/jaic --transforms shuffle,split gen:1:200
PYTHONPATH=tools python3 tools/differential/jaic_meta.py --jaic target/release/jaic upstream:60 --seed 7
PYTHONPATH=tools python3 tools/differential/jaic_meta.py --jaic target/debug/jaic path/to/program.jai
```

## What is compared

Every program is compiled with `jaic -check` unchanged and once per variant. A program that runs (generated programs, corpus programs with a recorded result, regressions that print) is also run with `jaic -interp`.

| Compared | Rule |
| --- | --- |
| exit status, crash, timeout | equal |
| diagnostics | equal after mapping every position back to the original file and line, and renamed locals back to their names |
| compile-time output | equal; as a set of lines when declarations moved |
| run output and status | equal, unless the program prints its own source location and lines moved |

The compiler reports the first error it finds, and which one is first follows the order of the source. When declarations moved and the program does not compile, a different first error is listed as soft and does not fail the run. A different exit status always fails.

A mismatch is repeated once. One that does not repeat is listed as flaky. A confirmed one is reduced and saved.

## Transformations

Each one is listed with the reason it cannot change the result. `rename_locals`, `comments`, `wrap_if` and `add_unused` keep every original line and column where it was, so diagnostics compare exactly, in order.

| Name | Change | Why the result stays |
| --- | --- | --- |
| `shuffle` | Permute the top-level declarations, imports and loads of a file. A scope directive (`#scope_file` and friends) ends a group: names stay between the same directives. A comment directly above a declaration moves with it. | Top-level declarations are not processed in source order, and a declaration may depend on one in any file ([declarations](../language/declarations.md#declaration-order), [compilation model](../language/compilation-model.md#compilation-order)). Where an import or load appears does not matter ([imports](../language/imports.md)). |
| `split` | Move some declarations into new files the original `#load`s. Skipped for a file with scope directives. | The same rule across files, and a file is loaded once wherever the `#load` is ([imports](../language/imports.md#load-directive)). Imports are visible to the whole program, so the original keeps them. |
| `build_string` | Move some declarations (not `main`) into a string, and compile through a build program that adds the string with `add_build_string` when the compiler sends the first file message (`FILE`), the first typechecked message (`TYPECHECKED`) or the `TYPECHECKED_ALL_WE_CAN` phase. The control is the same build program adding nothing. Skipped for programs with a metaprogram of their own, and for programs with a top-level `#run`, `#assert`, `#poke_name` or `#if` condition, which need their names when they are reached. | A name nobody declares yet waits while a metaprogram can still add code, up to the phase message ([directives-insert](../language/directives-insert.md)); declarations resolve out of order. |
| `wrap_if` | Wrap neighbouring top-level declarations in `#if true { }`, one or two deep. | A static if has no scope of its own: its declarations belong to the enclosing scope ([static-if](../language/static-if.md#scope)). |
| `add_unused` | Add unused procedures, structs, enums, constants, polymorphic procedures that are never instantiated, and named imports of stdlib modules (`name :: #import "Math";`), under names that occur nowhere in the program. | Nothing refers to them and they clash with nothing; a named import adds no unqualified names, and repeated imports are deduplicated ([imports](../language/imports.md#deduplication)). |
| `rename_locals` | Rename local variables and loop variables to names of the same length, so columns stay put. | A local is only seen inside its scope. Only locals whose every use is a plain use inside the declaration's scope are renamed; procedures with `#insert`, `#code`, backticks, `using`, macros or types declared inside are left alone, as are names used as members, named arguments or literal fields. |
| `comments` | Insert blank lines, `//` comments and `/* */` comments between lines, never inside a string, here-string or comment. | White space and comments are not tokens. |

Several can be stacked in one variant (`--stack`); `build_string` is applied last.

Not used:

- Reordering struct members. Layout is observable through `size_of`, offsets, `#as`, `using`, positional literals, foreign structs and `Type_Info`, and which of those a program uses cannot be told from the text with enough certainty.
- Renaming parameters, members or top-level names. Callers can name arguments, and other files can use the names.
- Anything that adds code after `TYPECHECKED_ALL_WE_CAN`, which the language does not promise to accept.

Programs that print `#location`, `#line`, `#file`, `#filepath` or a stack trace are compared by diagnostics and status only after a transformation that moves lines.

## Inputs

| Set | Programs |
| --- | --- |
| `positive`, `negative` | `tests/corpus`; the positive ones that record a result also run |
| `regressions`, `semantics` | `tests/compiler`; regressions that print also run |
| `examples` | `examples/` entry points, compile only |
| `gen:SEED:COUNT` | `tools/differential/jaigen.py` programs, which run |
| `upstream:COUNT[:SEED]` | a seeded sample of the reviewed upstream corpus, compile only |
| a `.jai` path | that program; it runs |

Each variant is built in a scratch directory that hard-links the program's folder (the folder `../` loads reach, if more). The reviewed upstream programs run in the same sandbox as `jaic_sweep.py upstream`: no network, writes only to the scratch directory; a platform without a sandbox refuses them.

## Reduction

A confirmed mismatch is reduced with the passes of `jaic_reduce.py` (`shrink`): the original program loses lines and blocks while the same transformations with the same seed still produce the same kind of difference. The original and the variant are saved under `--out` (default `target/metamorphic/<case>-<transformations>/`) as `original/` and `variant/`, with `case.json` (the seed, the transformations and the command to compile each). Compile `original/` and `variant/` with `jaic -check`; the results should agree. `--no-reduce` skips this, `--reduce-runs` limits the compiler runs one reduction may use.

## Options

`--seed` (every random choice), `--rounds` (variants per transformation and program), `--transforms`, `--stack`, `--filter`, `--jobs`, `--shard K/N`, `--time-budget SECONDS`, `--summary FILE`, `--json FILE`, `--out`. Exit status 1 when a confirmed mismatch is found.

CI runs it nightly in `differential.yml` (the `metamorphic` job, sharded), with the seed derived from the date so each night tries other choices, and writes the table of mismatches to the run summary. A failing run uploads the reduced cases.

## Tests

`tools/differential/test_metamorph.py` covers the lexer, the layout, every transformation (including that each kept line comes from the original line it claims), diagnostic mapping and the comparison rules:

```sh
PYTHONPATH=tools:tools/differential python3 -m unittest differential.test_metamorph
```

A new transformation goes in `tools/differential/metamorph.py` with `@transform("name")`, a row in the table above that says why it cannot change the result, and tests.
