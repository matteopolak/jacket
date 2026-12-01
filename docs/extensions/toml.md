# TOML

`Extensions/Toml` is an in-memory TOML 1.1 parser and semantic writer, plus a typed path (`from_toml`, `to_toml`) that maps structs without building a document ([toml-typed](toml-typed.md)). It keeps semantic values, not comments or layout, so it is not an in-place configuration editor. It has no null value and supports TOML 1.1 only, with no 1.0 switch.

| Parser | Conformance comparison | Benchmarked | Notes |
| --- | --- | --- | --- |
| `Extensions/Toml` | subject of the suite | yes | TOML 1.1 |
| Rust `toml` crate | yes | yes (`toml-rust` example) | built by `tools/stdlib/toml/build_rust.py` |
| Python `tomllib` | yes | yes | needs TOML 1.1 support |
| Community Jai parser | no | yes | only inside the `tools/bench` sandbox |

```jai
#import "Extensions/Toml";

doc, error := parse_toml("name = 'tool'\n");
assert(error.kind == .NONE);
assert(toml_get(doc.root, "name").text == "tool");
text, output_error := write_toml(doc.root);
assert(output_error.kind == .NONE);
free(text);
free_toml(*doc);
```

## Ownership

`parse_toml` returns an owning `Toml_Document` and a structured error. The document keeps its own source copy, decoded strings and stable value nodes, so a node pointer stays valid until `free_toml`.

- On failure, all partial storage is released and the document is empty.
- `free_toml` uses the allocator captured at parse time and is safe to call twice. That allocator and its state must outlive the document.
- Do not shallow-copy a document.

## Reading and changing nodes

Treat a node's kind, container arrays and internal fields as read-only. Change text, fractions and attachments through the builder procedures. Nodes belong to one document: builder insertion rejects cross-document nodes, shared children, roots and cycles, and nodes cannot be removed or reparented.

`toml_get(table, key)` treats dots literally and returns null for an absent key or a non-table. Wide tables use an index tree and small ones a linear scan; both keep insertion order.

## Writing

`write_toml` returns text allocated from the caller's current allocator. Free it with that same allocator.

- Keys of letters, digits, `_` and `-` are bare. Others are quoted.
- Plain values go first, then `[header]` tables and `[[header]]` arrays of tables. An empty table is a bare `[header]`. A table inside a mixed array stays inline.
- Floats use the shortest digits that read back as the same binary64. They always keep a fraction or exponent.

## Dates and times

Dates and times keep civil fields with exact fractional digits and fixed offsets. Nothing reads a clock or timezone.

- `-00:00` stays distinct from `+00:00`.
- A `:60` second is kept for offset and local values without checking historical leap seconds; values above 60 are rejected.
- Fractions and offsets are never clamped.

## Errors

Errors have static messages and numeric half-open byte spans, so they outlive the input and the document. Lines and Unicode-scalar columns count from one. A duplicate declaration carries the earlier span as `related`. Invalid UTF-8 is rejected.

## Statement history

`record_statements = true` keeps an ordered list of assignments and headers. Each has its value, byte span, line and header depth. `toml_statement_path` writes the decoded key path into caller storage. Events describe the original source, not later edits.

## Limits

`Toml_Options` bounds input bytes, depth, nodes, each decoded key, string and fraction, numeric token size, retained allocation and output bytes. Exceeding one returns `.LIMIT`, separate from syntax and range errors.

Retained limits count requested payload, not allocator metadata, and rejected operations spend no budget. `write_toml` applies the depth, node, per-field and output limits.

| Option | Default |
| --- | ---: |
| Input | 16 MiB |
| Depth | 128 |
| Nodes | 1,048,576 |
| Each decoded key/string/fraction | 16 MiB |
| Numeric token | 4,096 B |
| Retained document allocation | 128 MiB |
| Written output | 32 MiB |
| Statement history | off |

The core does no file or network access and depends on `Basic` and `String`. The test-only tagged-JSON adapter uses `Extensions/Json`.

## Conformance

The decoder and encoder run the whole applicable `toml-lang/toml-test` inventory with the explicit 1.1 profile. The version, commit and hashes are pinned in `tools/stdlib/toml/pin.json`; updating the pin means reviewing hashes, licensing and case counts.

The runner compares every result id against the profile manifest and rejects missing, duplicate or skipped cases. Decoder errors must exit exactly 1, so a crash is not a valid rejection. The suite checks only millisecond date precision and treats signed float zeros as equal, so local tests cover those. Rust `toml` and Python `tomllib` are the independent parsers the results are compared with.

```sh
export PYTHONPATH="$PWD/tools"
python3 tools/stdlib/toml/run.py --jaic /absolute/path/to/jaic --cache /tmp/toml-suite --report /tmp/toml-result.json
python3 tools/stdlib/toml/run.py --jaic /absolute/path/to/jaic --cache /tmp/toml-suite --report /tmp/toml-statements.json --record-statements
python3 tools/stdlib/toml/run_wasi.py --jaic /absolute/path/to/jaic --cache /tmp/toml-wasi --report /tmp/toml-wasi.json
python3 tools/stdlib/toml/compare_conformance.py --cache /tmp/toml-suite --python --rust /absolute/path/to/toml-rust
python3 tools/stdlib/toml/settings.py --own /absolute/path/to/settings-adapter --rust /absolute/path/to/toml-rust --report /tmp/toml-settings.json
python3 tools/stdlib/toml/differential.py --own /tmp/toml-suite/decoder --rust /absolute/path/to/toml-rust --report /tmp/toml-differential.json
```

The Python reader needs TOML 1.1 support. Its version is `python_toml` in `.github/pins.json`, separate from the ordinary CI Python; `tools/ci/pins.py sync` updates the job-local setting.

CI runs both profiles (default and `--record-statements`) once per native platform and CPU, and under WASI with Node on Linux x64. The pinned runner has no Windows ARM64 controller, so ARM64 jobs pass `--runner-asset windows-amd64.exe` and `--expected-windows-cpu arm64` to check that the parser itself is native.

## Performance

`benchmarks/compare/toml/measure.py` times four tasks against the Rust `toml-rust` example, the pinned community Jai parser and Python:

- read: parse and free the tree
- lookup: every root key
- write: serialize a prebuilt tree
- the `jaifmt` configuration load

Method:

- Every Jai client uses the same compiler flags: `-O2 -no_debug_info`.
- Inputs come from `tools/stdlib/toml/workloads.py`: valid files from 155 B to 10 MiB, including the repository `jacket.toml`. Every result is first checked for the same semantic output.
- Each task and input gets three unscored warm-up rounds, then twelve scored rounds. Report medians of paired samples, not ratios of medians.
- Do not time anything while a build runs. On a shared machine, alternate old and new runs and report medians with the load average.
- Writing a hand-built table with no lookup index checks duplicate keys with a per-write hash set. Tables built with `toml_insert`, or parsed, carry an index and skip it.

```sh
python3 tools/stdlib/toml/prepare_community.py --archive /tmp/toml-jai.tar.gz --output /tmp/toml-imports
python3 tools/stdlib/toml/build_rust.py --target-dir /tmp/toml-target --receipt /tmp/toml-rust.json
python3 tools/stdlib/toml/workloads.py --output /tmp/toml-inputs
python3 benchmarks/compare/toml/measure.py --scratch /tmp/toml-bench --jaic /path/to/jaic \
  --community-dir /tmp/toml-imports --community-archive /tmp/toml-jai.tar.gz --build
python3 benchmarks/compare/toml/measure.py --scratch /tmp/toml-bench --rust /tmp/toml-target/release/examples/toml-rust \
  --rust-receipt /tmp/toml-rust.json --workloads /tmp/toml-inputs --invalid-workloads /tmp/toml-inputs/invalid --verify-only
```

Replace `--verify-only` with `--pilot`, then `--freeze-plan` and `--batch-plan <plan> --run` for a full comparison. `benchmarks/compare/toml/formatter_batch.jai <file> <iterations>` times the `jaifmt` config load.

## Changing it

- `module.jai` holds the public model. `reader.jai` holds the declaration state and grammar. `scalar.jai` holds UTF-8, strings, numbers and dates. `writer.jai` holds output. `index.jai` holds lookup and insertion.
- The parser tracks how each table was introduced (implicit parent, header, dotted key, closed inline table or array of tables) to apply the duplicate and redefinition rules. Keep that declaration state separate from the semantic model.
- Add a regression before changing what is accepted, especially for cross-notation duplicates, date precision, failure cleanup and spans.
- Typed decoding restates the declaration rules in `toml_enter` (`decode.jai`). Change it together with `toml_parent` and `toml_header` in `reader.jai`.
