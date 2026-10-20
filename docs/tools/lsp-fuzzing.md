# Language server typing sessions

A seeded checker that types into documents the way an editor does and asks the language server the same questions before, during and after, to find answers that get lost, change or contradict a fresh start. Use it after touching `jai-language-server`, the IDE parts of `jaic` (`parser/ide.rs`, `ide/`, `sema/ide_sketch.rs`) or incremental analysis.

## What it is


|---|---|
| a | no request panics or runs past the time budget; a watchdog ends a hung process (exit 112) |
| b | with the edited region balanced, definition, hover, tokens and diagnostics outside it equal the baseline mapped through the edits |
| c | back at the original text, everything equals the baseline |
| d | every Nth version equals a fresh `Session` on the same text, unless some open document reports an incomplete lexical edit (the session leaves an edited comment or literal out of its analysis, and so does what loads it; a fresh session lexes the text as it is) |
| e | diagnostic ranges are ordered, inside the document, on character boundaries, without duplicates |
| f | the server's text equals the checker's copy after each change |
| g | text that lexes has no literal left out of the analysis |
| h | asking the baseline's requests twice gives the same answers |

Traffic: typing a statement or declaration one character at a time (auto-closed brackets and quotes included), backspacing, deleting and retyping a token or line, pastes, unclosed brackets, strings and comments closed later, undo to the exact original, whole-document reverts, and the same edits in a second open document that the first loads. Edits stay inside one region of a document (a procedure body, or the end of the file), so the rest has a known answer.

## How to run it

The fast slice, a few fixed seeds over `tests/lsp/typing/` (a program and the file it `#load`s) and `tests/lsp/partial/`:

```sh
cargo test -p jai-language-server --test typing_session
```

At scale, over any files (stdlib tests, examples), release build, one process:

```sh
cargo run --release -p jai-language-server --example typing_fuzz -- \
    --seeds 0..20 --scenarios 6 --diff-every 7 stdlib/Hash/tests/scalars.jai examples/*.jai
# or: --list FILE (one path per line), --stdlib DIR
```



```sh
fuzz/run.sh lsp_typing 600
```

The input is a document, then optionally a NUL and the bytes that choose the edits. Saved crashes go in `fuzz/regressions/lsp_typing/` and replay in `cargo test` (see [testing tools](testing.md)).

## How to change it

- A new kind of edit traffic is a `scenario_*` method on `Rig`, picked in `run_scenario`.
- A new query is a `Query` variant (every request goes through it so a failing run can be replayed) and a field of `Snapshot`.
- Where the choices come from is the `Choices` trait: `Seeded` for the example and test, the fuzzer's bytes for libFuzzer.
- A fixed failure becomes a test in `crates/jai-language-server/tests/fuzz_regressions.rs` or a fixture under `tests/lsp/typing/`.
- A use of a name an analysis never checked (a call inside a body that cannot be checked on this host) is answered by checking its callee on demand, like semantic tokens do (`ide_note_callee_at`), so hover and definition do not depend on which request came first. Test `typing_regressions.rs`.

## Configuration

`Config` (in `typing_session.rs`): `scenarios`, `diff_every`, `probes`, `full_probes`, `budget`, `hang`, `outside`, `max_failures`. The example takes `--seeds A..B`, `--scenarios N`, `--diff-every N`, `--stdlib DIR`, `--list FILE`. With `TYPING_FUZZ_DUMP=DIR` set, each failure also writes every open document's whole text to `DIR/<failure>-<doc>-<file name>`, so the failing state can be opened fresh in a test. The environment is the one `jailsp` starts with: the stdlib directory and `find_preload`.

## Dependencies

`jai-language-server` (public `Session` API only) and `jaic`. The libFuzzer target adds `jai-wasm` for the playground environment and `arbitrary` for the byte-driven choices.
