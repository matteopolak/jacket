# Language server typing sessions

A seeded checker that types into documents the way an editor does and asks the language server the same questions before, during and after, to find answers that get lost, change or contradict a fresh start. Run it after touching `jai-language-server`, the IDE parts of `jaic` (`parser/ide.rs`, `ide/`, `sema/ide_sketch.rs`) or incremental analysis.

```sh
cargo test -p jai-language-server --test integration typing_session::        # fast slice, fixed seeds
cargo run --release -p jai-language-server --example typing_fuzz -- \
    --seeds 0..20 --scenarios 6 --diff-every 7 stdlib/Hash/tests/scalars.jai examples/*.jai
fuzz/run.sh lsp_typing 600                                      # libFuzzer
```


## What a session checks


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


## Adding traffic, queries and exemptions

- New edit traffic: a `scenario_*` method on `Rig`, picked in `run_scenario`.
- New query: a `Query` variant (so a failing run can replay it) and a field of `Snapshot`.
- Where choices come from is the `Choices` trait: `Seeded` for tests, the fuzzer's bytes for libFuzzer.
- A fixed failure becomes a test in `crates/jai-language-server/tests/fuzz_regressions.rs` or a fixture under `tests/lsp/typing/`.

## Options

`Config` in `typing_session.rs`: `scenarios`, `diff_every`, `probes`, `full_probes`, `budget`, `hang`, `outside`, `max_failures`. The example takes `--seeds A..B`, `--scenarios N`, `--diff-every N`, `--stdlib DIR`, `--list FILE`. `TYPING_FUZZ_DUMP=DIR` writes each failing document's text to `DIR`.

## Requirements

`jai-language-server` (public `Session` API only) and `jaic`. The libFuzzer target adds `jai-wasm` and `arbitrary`.
