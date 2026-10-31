

## How it works


| check | finding kinds | what fails |
|---|---|---|
| a | `a-error`, `a-request`, `a-crash` | an error diagnostic on accepted code, a request that errors, a panic or hang |
| a | `a-dead-ran` | a region the server marks unreachable whose marker statement prints when the program runs (the script inserts `print` markers and runs the program) |
| b | `b-hover`, `b-definition`, `b-definition-target` | an identifier the compiler resolved (from the compiler's recorded refs) with no hover, no definition, or a definition somewhere other than its declaration |
| c | `c-blank`, `c-format`, `c-edit` | hover, definition and diagnostics change beyond shifted positions after inserting blank lines or running `jaifmt`; editing an open session into that text differs from opening it fresh |
| d | `d-member`, `d-literal` | completion after `value.` misses a member the code uses there; completion in a struct literal misses a field |

The blank-line comparison ignores `line:column` pairs in hover text, since a constant that prints where a literal is changes with the layout. A member of a distinct string or array (`name.count` on a `#type,isa string`) is builtin, so it is not expected to have a declaration. Member completion (`d-member`) in a polymorphic body offers the members of every instance's receiver. `jaigen` programs have no reversed ranges and no compound assignment that reads its target, so the lints on those stay quiet.

A chunk that crashes or hangs is rerun file by file, so one bad file does not hide the others. Upstream files run inside the corpus sandbox (`tools/corpus/upstream_sandbox.py`), as the upstream sweep does; cases that need special build setup (`args`, `files`, `setup`, ...) or are still `"review": "pending"` are skipped.


## Running it

```sh
```

One file, by hand, with the hover, definition and completion at a position (1-based line, 0-based character):

```sh
```


## How to change it

- New check: add a finding kind in `checks.rs` (or `metamorphic.rs` for edit-based ones) and gate it on a letter in `--checks`.
- `--update-known` only rewrites keys for the files checked in that run, so a sharded or set-limited run keeps the others.

## Configuration

| flag | default | meaning |
|---|---|---|
| `--sets` | `stdlib,compiler,examples,jaigen` | which file sets |
| `--jaigen N` | 20 | jaigen seeds `0..N`, written under the target dir |
| `--shard I/N` | `1/1` | every Nth file from the Ith |
| `--probes` | 300 | identifiers sampled per file |
| `--checks` | `abcd` | which checks run |
| `--out DIR` | none | write `reports.jsonl` and `summary.json` |
| `--no-sandbox` | off | run upstream unconfined (CI only) |

## Dependencies

`jaic` (the compiler and its IDE facts), `jai-language-server`'s `Session`, `target/jaifmt`, `tools/differential/jaigen.py`, `tools/corpus/upstream_sandbox.py`. Related: [language server typing sessions](lsp-fuzzing.md) checks the same server under random typing.

## Partial edits

`PYTHONPATH=tools python3 tools/dev/lsp_partial_edits.py <paths>` is a hand-run companion: it runs the `partial_edit_coverage` example (`crates/jai-language-server/examples/partial_edit_coverage.rs`) once per file in its own process with a timeout, so one hanging file cannot stall the rest, and prints a JSON report. Nothing in CI runs it.
