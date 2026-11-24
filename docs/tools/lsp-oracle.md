

```sh
```


## How it works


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

## How to change it

- **New check:** add a finding kind in `checks.rs` (or `metamorphic.rs` for edit-based ones) and gate it on a letter in `--checks`.

## Configuration

| Flag | Default | Meaning |
| --- | --- | --- |
| `--sets` | `stdlib,compiler,examples,jaigen` | file sets |
| `--jaigen N` | 20 | jaigen seeds `0..N` |
| `--shard I/N` | `1/1` | every Nth file from the Ith |
| `--jobs`, `--chunk` | 2, 8 | parallel processes, files per process |
| `--probes` | 300 | identifiers sampled per file |
| `--checks` | `abcde` | which checks run |
| `--timeout`, `--check-timeout` | 120, 60 | seconds per file |
| `--out DIR` | none | write `reports.jsonl` and `summary.json` |
| `--no-sandbox` | off | run upstream unconfined (CI only) |

## Dependencies

`jaic`, `jai-language-server`'s `Session`, `target/jaifmt`, `tools/differential/jaigen.py`, `tools/corpus/upstream_sandbox.py`. See also [typing sessions](lsp-fuzzing.md). `tools/dev/lsp_partial_edits.py <paths>` is a hand-run companion that runs the `partial_edit_coverage` example once per file with a timeout.
