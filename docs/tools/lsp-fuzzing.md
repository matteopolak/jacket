# Language server typing sessions

A seeded checker that types into documents the way an editor does and asks the language server the same questions before, during and after, to find answers that get lost, change or contradict a fresh start. Run it after touching `jai-language-server`, the IDE parts of `jaic` (`parser/ide.rs`, `ide/`, `sema/ide_sketch.rs`) or incremental analysis.

```sh
cargo test -p jai-language-server --test integration typing_session::        # fast slice, fixed seeds
cargo run --release -p jai-language-server --example typing_fuzz -- \
    --seeds 0..20 --scenarios 6 --diff-every 7 stdlib/Hash/tests/scalars.jai examples/*.jai
fuzz/run.sh lsp_typing 600                                      # libFuzzer
```

Run one process at a time; a session compiles the document many times. A failure prints the file, seed, check, the last edits and the text, and exit status is 1. Check d failures are minimized by delta debugging.

## What a session checks

`crates/jai-language-server/examples/support/typing_session.rs` opens real files in a `Session`, records a baseline (diagnostics, semantic tokens, definition and hover at sampled identifiers), then sends incremental edits with rising versions and queries between them. It needs no expected answers, only these checks:

| Check | Verifies |
| --- | --- |
| a | no request panics or runs past the time budget |
| b | outside the edited region, answers equal the baseline mapped through the edits |
| c | back at the original text, everything equals the baseline |
| d | every Nth version equals a fresh `Session` on the same text |
| e | diagnostic ranges are ordered, in bounds and without duplicates |
| f | the server's text equals the checker's copy |
| g | text that lexes has no literal left out of the analysis |
| h | asking the baseline's requests twice gives the same answers |

Every session, the fresh ones too, runs without a wall-clock check limit: a limit hit in one session and not in the other (slow runners, an instrumented fuzz build) would make a check partial in different places and read as a difference. A runaway `#run` is bounded by the evaluation budget and `Config::budget`.

Traffic includes typing one character at a time (with auto-closed brackets), backspacing, retyping, pastes, unclosed brackets closed later, undo to the original, and the same edits in a second open document. The libFuzzer target runs checks a, c, d and e; saved crashes go in `fuzz/regressions/lsp_typing/` and replay in `cargo test`.

## Adding traffic, queries and exemptions

- New edit traffic: a `scenario_*` method on `Rig`, picked in `run_scenario`.
- New query: a `Query` variant (so a failing run can replay it) and a field of `Snapshot`.
- Where choices come from is the `Choices` trait: `Seeded` for tests, the fuzzer's bytes for libFuzzer.
- A fixed failure becomes a test in `crates/jai-language-server/tests/fuzz_regressions.rs` or a fixture under `tests/lsp/typing/`.
- Check b has exemptions where a difference is legitimate (samples at `#run` and `#string` bodies, usage lints, compile-time errors, the procedure header line, hover text inside polymorphic structs). Add a new one to `sample_identifiers`, `usage_lint`, `near_region` or `in_poly_struct`, and check it with a fuzz run without it. Remaining differences are decided by a fresh session (`fresh_agrees`, `fresh_probe_agrees`).

## Options

`Config` in `typing_session.rs`: `scenarios`, `diff_every`, `probes`, `full_probes`, `budget`, `hang`, `outside`, `max_failures`. The example takes `--seeds A..B`, `--scenarios N`, `--diff-every N`, `--stdlib DIR`, `--list FILE`. `TYPING_FUZZ_DUMP=DIR` writes each failing document's text to `DIR`.

## Requirements

`jai-language-server` (public `Session` API only) and `jaic`. The libFuzzer target adds `jai-wasm` and `arbitrary`.

# Workspace work

A second checker opens a multi-program workspace on disk with indexing set to all programs, applies edits, saves, reverts, undo, created and deleted files, `jacket.toml` edits, stdlib saves and restarts, and records the work the server did for each step. It finds answers that are right but cost too much: programs re-checked that do not read the changed file, indexing that stalls, an edit that waits.

```sh
cargo test -p jai-language-server --test integration workspace_session::     # fixed seeds, W3 to W6
cargo run --release -p jai-language-server --example workspace_fuzz -- \
    --generated --seeds 0..20 --steps 40 --fresh-every 10                    # small generated workspaces
cargo run --release -p jai-language-server --example workspace_fuzz -- \
    --dir examples --only imageview,basics,sum --known                       # fixed steps on a copy of examples/
cargo run --release -p jai-language-server --example workspace_fuzz -- \
    --dir examples --seeds 0..2 --workers                                    # whole examples/, compiling on workers
```

The workspace is copied to a temporary folder and the stdlib to another, so stdlib saves never touch the repository. `Session::compile_log` lists every program compiled and every body replaced, with the files each read and its seconds; the checker reads it after each step. Without `--workers` compiles run in the idle loop; with it they run on worker threads as in `jailsp`.

| Check | Verifies |
| --- | --- |
| W1 | A change to a file re-checks only the programs whose last compile read it, plus those that name a created or deleted file. Indexing from nothing compiles each program about once. |
| W2 | A save that changes no program text, and a `jacket.toml` comment, re-check nothing. A revert or undo re-checks no more programs than the edits it undoes (the report counts how many came from the cache). |
| W3 | An edited document's diagnostics need at most one program compile and arrive within `latency_factor` times a fresh server's check of that document alone plus `latency_slack`. |
| W4 | Indexing progress begins, only moves forward, ends, finishes in bounded steps, and never advances after more than two compiles without the counts moving. |
| W5 | The errors of every file equal a fresh server's over the same files and open buffers (every `--fresh-every` steps and at the end). |
| W6 | No panic, and no step past `Config::hang` (the process ends with status 112). |

Each seed prints the compiles per kind of step, restores served from the cache, the time to the edited document's diagnostics next to a fresh server's, the startup and restart times and the longest gap between two progress advances. `--no-scope` turns W1 and W2 off and leaves the numbers; the `cargo test` slice does the same until invalidation is exact.

## Corpus projects

`corpus/upstream` is untrusted. The checker parses and checks a copy of the project and runs no linking or program, but a trusted session also evaluates `#run` inside the interpreter's budget, and an untrusted one (`--untrusted`) does not index at all. Run corpus projects only inside the `tools/bench` sandbox, one process at a time, with `--dir corpus/upstream/<project>`.
