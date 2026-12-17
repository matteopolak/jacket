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

## Whole projects

`tools/lsp/project_compare.py` opens whole programs the way an editor does and compares the errors the server shows with `jaic -check`. The single-file comparison above opens each file as its own entry; this one keeps the real project shape: a build program that starts workspaces and loads plugins, many `#load`ed files, a `jacket.toml` with its own `[project]`.

```sh
cargo build --release -p jaic-cli -p jai-language-server
PYTHONPATH=tools python3 tools/lsp/project_compare.py --sets repo --runs 3
PYTHONPATH=tools python3 tools/lsp/project_compare.py --sets upstream --stress 4   # sandboxed
PYTHONPATH=tools python3 tools/lsp/project_compare.py --project examples/sitegen --entry main.jai
```

For each project it runs `jaic -check -no_dce -deps` on the entry (the server checks every body of the project's files, so the compiler does too), starts `jailsp` over stdio, opens the workspace folder, the entry and every project file the program read, then pulls diagnostics for each file and for the workspace (pulling again while the server asks for a refresh). Only error diagnostics from the compiler count; lints and `jacket.toml` problems do not. The project's own `jacket.toml` is used when it names the entry; otherwise the entry (and any `-I` folders of a corpus case) is sent as an open `jacket.toml`, as the single-file comparison does.

| Set | Projects |
| --- | --- |
| `repo` | every `jacket.toml` with a `[project]` table under `docs/examples` and `tools/lsp/fixtures`, each `examples/*/main.jai`, and each example or stdlib test source that drives the compiler as a build program |
| `upstream` | reviewed corpus cases with no setup, copy, link or driver and only `-I` arguments, whose program loads at least one other project file; sandboxed as above |

A finding is one of:

| Kind | Meaning |
| --- | --- |
| `lsp-only` | `jaic -check` accepts the program and the server reports an error in one of its files (when the compiler reports an error, the server's further ones are not compared: `jaic` stops at the type checker's first) |
| `jaic-only` | `jaic -check` reports an error on a line where the server reports none |
| `unstable` | the runs of one project differ, on either side |
| `hang` | the server did not answer within `--timeout`; the report holds the request in flight, the thread stacks (`gdb`, `lldb` or `eu-stack` on Linux, `sample` on macOS) and the server's log tail |
| `memory` | the server's resident memory passed `--max-rss` (default 6144 MiB); the report is as for `hang` |
| `crash` | the server exited |
| `jaic-hang` | `jaic -check` did not finish within `--jaic-timeout` |
| `jaic-crash` | `jaic -check` exited with a status other than 0 or 1 |

`--runs N` (default 3) opens each project N times; `--stress K` starts K busy processes first, so threads compete as on a loaded machine. Findings are keyed `entry|kind|file` and compared with `tools/lsp/project-compare-known.json`; a new key fails the run. Reports go to `--out DIR` (`reports.jsonl`, `summary.json`). Other flags: `--sets`, `--shard I/N`, `--jobs`, `--timeout`, `--jaic-timeout`, `--max-rss`, `--only`, `--refresh-rounds`, `--single-files`, `--update-known`, `--no-sandbox` (CI only), `--jaic`, `--jailsp`. `--project DIR --entry FILE` checks one project; add `--import DIR` for each `-I` folder, `--own-toml` when its `jacket.toml` already names the entry, and `--confine` to run it in the sandbox. A Linux machine without `bwrap` cannot run the upstream set.

The nightly workflow runs the `repo` set, three times each under four busy processes, in its `projects` job. The `upstream` set is local only, like the single-file one.

## Related tools

`jaic`, `jai-language-server`'s `Session`, `target/jaifmt`, `tools/differential/jaigen.py`, `tools/corpus/upstream_sandbox.py`. See also [typing sessions](lsp-fuzzing.md). `tools/dev/lsp_partial_edits.py <paths>` is a hand-run companion that runs the `partial_edit_coverage` example once per file with a timeout.
