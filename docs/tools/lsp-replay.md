# Language server edit replay

A test runner that applies real edit sequences to one long-lived `Session` and, after every step, compares what it answers with a `Session` opened fresh on the same texts. It guards anything that reuses or patches an earlier compile: kept compiles, last-good answers moved through a `Shift`, and per-body re-checks.

```sh
cargo nextest run -p jai-language-server --test integration replay::
```

## How a replay compares

`crates/jai-language-server/tests/replay.rs` holds a `Replay`: a project folder, a session over it and the open documents. `set` sends one edit (the changed middle between the common prefix and suffix), `write_disk` changes a file that is not open and reports it, `check` compares digests.

A digest (`jaic::ide::verify::Digest`) is a list of sorted sections:

- the compiler's facts (refs, scopes, calls, expansions, expression types, casts, receivers, fields, member uses, used names) written as what ids name, never as numbers;
- hover and definition answers at every reference the compiler recorded;
- the session's own diagnostics (lints included), hovers and definitions at every identifier of each open document.

`Session::fact_digest` reaches the compile that answers for a document. With `deferred` set the session may not compile for requests, so queries first answer from the last compile through a `Shift`; `check` then runs the compile (`warm_pending`) and compares.

`check_compile_stage` compares the check findings of the first publication (`Stage::Compile`) with a fresh session's and returns how many programs were compiled to answer it. Its lints are left out: they are the ones last published, moved (`carried_lints`), and a fresh session published none.

`check_round` runs `check_compile_stage`, then the whole round an editor asks for after an edit (`round`): diagnostics with lints, then, with compiles deferred as the server runs, the digest's hovers and definitions plus references and completion at every identifier, signature help in every call, and each document's semantic tokens, inlay hints and code actions. It compares the round with a fresh session's and returns how many programs the session compiled for it. Chain body edits through it to assert they compile nothing; a `check` in between does the same comparison without the count.

Scripts cover typing a statement, flipping `#run`/`#if`/`#insert`, editing a `#load`ed file open and on disk, renaming and retyping declarations, deleting a procedure and restoring it, and undo to the original text.

## Adding edits and facts

- A new kind of edit is a new test: build a `Replay`, call `set` and `check`.
- A new fact worth comparing goes in `facts_digest` (`crates/jaic/src/ide/verify.rs`). Library locations are written as the file alone so editing the library moves nothing.
- `ide_facts_golden::sweep` (ignored) writes the digest of every example and compiler regression program to `JAIC_DIGEST_DIR`. Run it before and after a change that only reorganizes how facts are stored, then `diff -r` the folders. A `#run` that prints a pointer differs between runs by design.

## Related tools

`jaic::ide::verify`, `jai-language-server`'s public `Session`, `test_support`. See also [typing sessions](lsp-fuzzing.md), which type into real files and compare with a fresh session by oracle.
