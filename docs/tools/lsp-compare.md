# Language server comparison with the compiler

Checks what the language server answers against what the compiler knows, on every file `jaic -check` accepts: stdlib tests, `tests/compiler`, `examples/`, the reviewed upstream corpus and `jaigen` programs. No expected answers are needed; the compiler's answers on accepted code decide.

```sh
cargo build --release -p jaic-cli -p jai-language-server --example lsp_compare
PYTHONPATH=tools python3 tools/lsp/compare.py --sets examples,compiler --jobs 2
PYTHONPATH=tools python3 tools/lsp/compare.py --sets upstream      # sandboxed
PYTHONPATH=tools python3 tools/lsp/compare.py path/to/file.jai
target/release/examples/lsp_compare --probe 12:8 path/to/file.jai  # one position by hand
```

CI runs it nightly in four shards (`.github/workflows/lsp-compare.yml`). Upstream runs are local only.

## What the comparison runs

`tools/lsp/compare.py` picks files, keeps those `jaic -check` accepts, and passes them in chunks to the `lsp_compare` example (`crates/jai-language-server/examples/lsp_compare.rs` and `lsp_compare/`). It opens each file in a `Session` and prints one JSON report per file.

The session is set up as an editor has it: the nearest `jacket.toml` above the file, plus a `[project] entry` naming the file. So `[lint]` excludes and overrides apply, and lint errors count as errors of check (a) only where the project lints the file. A file whose nearest `jacket.toml` has its own `[project]` table is reported with status `open` and skipped.

| Check | Fails when |
| --- | --- |
| a | accepted code has an error diagnostic, a request errors or hangs, or a region marked unreachable actually runs |
| b | an identifier the compiler resolved has no hover, no definition, or a definition elsewhere than its declaration |
| c | hover, definition or diagnostics change beyond shifted positions after inserting blank lines or running `jaifmt`, or editing a session into that text differs from opening it fresh |
| d | completion after `value.` misses a member the code uses, or a struct literal misses a field |
| e | go to definition on a note that compile-time code read misses one of the places that read it ([note readers](../compiler/note-readers.md)) |

- The sessions have no wall-clock check limit (`set_check_time_limit(0.0)`): on a busy machine a limit would cut a check short in different places for each session and show up as differences. The evaluation budget still bounds runaway compile-time code.
- A file that a neighbouring `#load` (beside it or one folder up) reaches, where that loader fails `jaic -check`, is left out: the server checks a loaded file inside the program that loads it, so a negative fixture's support file or the member of a module that is broken on purpose is wrong wherever it is opened.
- A name in a macro or polymorphic body is reached once per instance, and each instance may resolve it to a different declaration (a caller's local, say). The definition check accepts any of them. A parameter that `#bake_arguments` fixed is a constant in the baked copy whose declaration is the argument; the server answers the parameter, so the check only asks for a definition there.
- Blank lines are not inserted below a comment or a `#program_export` line: the docs above belong to the declaration below both.
- A struct literal's type is the one recorded for the expression that ends at its closing brace, so `(Outer.{}).first` does not stand for `Outer.{}`.
- A crashing chunk is rerun file by file. Upstream files run inside the corpus sandbox; cases needing special setup or still pending review are skipped.
- Findings are keyed `path|kind|name` and compared with `tools/lsp/compare-known.json`. A new key fails the run (exit 1); a known key no longer found is printed so it can be removed.

## Adding checks and handling findings

- **New check:** add a finding kind in `checks.rs` (or `metamorphic.rs` for edit-based ones) and gate it on a letter in `--checks`.
- **False positive:** narrow the check. A real server gap that won't be fixed now: run with `--update-known` and commit the new `compare-known.json` lines. It only rewrites keys for the files checked in that run.
- Each comparison process compiles each file several times. Keep `--jobs` low on a 16 GiB machine and don't run it next to `cargo test`.

## Flags

| Flag | Default | Meaning |
| --- | --- | --- |
| `--sets` | `stdlib,compiler,examples,jaigen` | file sets |
| `--jaic`, `--example`, `--jaifmt` | release builds | binaries used |
| `--jaigen N` | 20 | jaigen seeds `0..N` |
| `--shard I/N` | `1/1` | every Nth file from the Ith |
| `--jobs`, `--chunk` | 2, 8 | parallel processes, files per process |
| `--probes` | 300 | identifiers sampled per file |
| `--checks` | `abcde` | which checks run |
| `--timeout`, `--check-timeout` | 120, 60 | seconds per file |
| `--out DIR` | none | write `reports.jsonl` and `summary.json` |
| `--update-known` | off | rewrite `compare-known.json` |
| `--no-sandbox` | off | run upstream unconfined (CI only) |

## Related tools

`jaic`, `jai-language-server`'s `Session`, `target/jaifmt`, `tools/differential/jaigen.py`, `tools/corpus/upstream_sandbox.py`. See also [typing sessions](lsp-fuzzing.md). `tools/dev/lsp_partial_edits.py <paths>` is a hand-run companion that runs the `partial_edit_coverage` example once per file with a timeout.
