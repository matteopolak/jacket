# TOML

`Extensions/Toml` is an in-memory TOML 1.1 parser and semantic writer, with a [typed path](toml-typed.md) (`from_toml`, `to_toml`) that maps structs without building a document. It keeps values rather than comments or layout, so it isn't an in-place configuration editor, and it has no null and no TOML 1.0 switch.

```jai
#import "Basic";
#import "Extensions/Toml";

main :: () {
    doc, error := parse_toml("name = 'tool'\nstarted = 1979-05-27 07:32:00Z\n\n[limits]\nmax = 0x10\n");
    assert(error.kind == .NONE);
    defer free_toml(*doc);

    print("%\n", get(doc.root, "name").text);
    print("%\n", get(get(doc.root, "limits"), "max").integer);
    text, _ := to_toml(doc.root);
    print("%", text);
    free(text);

    _, problem := parse_toml("a = 1\na = 2\n");
    print("% % %\n", problem.kind, problem.message, problem.line);
}
```

```text
tool
16
name = "tool"
started = 1979-05-27T07:32:00+00:00

[limits]
max = 16
DUPLICATE key or table is already defined 2
```

## Documents

`parse_toml` returns an owning `Toml_Document` and a structured error. The document keeps its own copy of the source, decoded strings and stable value nodes, so a node pointer stays valid until `free_toml`, which uses the allocator captured at parse time (which must outlive it) and is safe to call twice. A failure releases the partial storage and leaves the document empty, and a document mustn't be shallow-copied.

Treat a node's kind, container arrays and internal fields as read-only, and change text, fractions and attachments through the builder procedures. Nodes belong to one document: insertion rejects nodes of another, shared children, roots and cycles, and nodes can't be removed or moved. `get(table, key)` takes dots literally and returns null for an absent key or a non-table, using an index tree for wide tables and a linear scan for small ones, both keeping insertion order.

`to_toml` returns text from your current allocator, to be freed with it. Keys of letters, digits, `_` and `-` are bare and others quoted; plain values go first, then `[header]` tables and `[[header]]` arrays of tables; an empty table is a bare header; a table in a mixed array stays inline; and floats are the shortest digits that read back the same, always with a fraction or exponent.

Dates and times keep their civil fields, exact fractional digits and fixed offsets and read no clock or zone. `-00:00` stays distinct from `+00:00`, a `:60` second is kept for offset and local values without checking leap seconds (above 60 is rejected) and fractions and offsets are never clamped. Errors have static messages and half-open byte spans that outlive the input and document, lines and Unicode scalar columns counted from one, a duplicate carrying the earlier span in `related`, and invalid UTF-8 is rejected. `record_statements = true` keeps an ordered list of assignments and headers with their value, byte span, line and header depth, `toml_statement_path` writing the decoded key path into your storage; they describe the source, not later edits.

## Limits

`Toml_Options` bounds input, depth, nodes, each decoded key, string and fraction, numeric token size, retained allocation and output, exceeding one returning `.LIMIT`. Retained limits count requested payload rather than allocator metadata, rejected operations spend nothing and `to_toml` applies the depth, node, per-field and output limits.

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

The core does no file or network access and depends on `Basic` and `String`; a test-only tagged JSON adapter uses `Extensions/Json`.

## Conformance and performance

| Parser | Conformance comparison | Benchmarked | Notes |
| --- | --- | --- | --- |
| `Extensions/Toml` | subject of the suite | yes | TOML 1.1 |
| Rust `toml` crate | yes | yes (`toml-rust` example) | built by `tools/stdlib/toml/build_rust.py` |
| Python `tomllib` | yes | yes | needs TOML 1.1 support |
| [toml-jai](https://github.com/sjorsdonkers/toml-jai) | read and write round trips | yes | pinned in `tools/stdlib/toml/community-pin.json`, run only inside the `tools/bench` sandbox |

The decoder and encoder run the whole applicable `toml-lang/toml-test` inventory with the explicit 1.1 profile, its version, commit and hashes pinned in `tools/stdlib/toml/pin.json` (updating it means reviewing hashes, licensing and case counts). The runner compares every result id with the profile's manifest, rejecting missing, duplicate or skipped cases, and a decoder error must exit exactly 1, so a crash isn't a rejection. The suite checks dates only to the millisecond and treats signed float zeros as equal, which local tests cover, and Rust `toml` and Python `tomllib` are the independent comparisons.

```sh
python3 tools/stdlib/toml/run.py --jaic /absolute/path/to/jaic --cache /tmp/toml-suite --report /tmp/toml-result.json
python3 tools/stdlib/toml/run.py --jaic /absolute/path/to/jaic --cache /tmp/toml-suite --report /tmp/toml-statements.json --record-statements
python3 tools/stdlib/toml/run_wasi.py --jaic /absolute/path/to/jaic --cache /tmp/toml-wasi --report /tmp/toml-wasi.json
python3 tools/stdlib/toml/compare_conformance.py --cache /tmp/toml-suite --python --rust /absolute/path/to/toml-rust
python3 tools/stdlib/toml/settings.py --own /absolute/path/to/settings-adapter --rust /absolute/path/to/toml-rust --report /tmp/toml-settings.json
python3 tools/stdlib/toml/differential.py --own /tmp/toml-suite/decoder --rust /absolute/path/to/toml-rust --report /tmp/toml-differential.json
```

The Python reader needs TOML 1.1 support, its version being `python_toml` in `.github/pins.json` (`tools/ci/pins.py sync` updates the job setting). CI runs both profiles, default and `--record-statements`, once per native platform and CPU, and under WASI with Node on Linux x64; the pinned runner has no Windows ARM64 controller, so those jobs pass `--runner-asset windows-amd64.exe` and `--expected-windows-cpu arm64` to check the parser is native.

`benchmarks/compare/toml/measure.py` times reading and freeing, looking up every root key, writing a prebuilt tree and loading the `jaifmt` configuration against Rust, the community Jai parser and Python. Jai clients share the flags `-O2 -no_debug_info`, inputs from `workloads.py` range from 155 B to 10 MiB and include the repository `jacket.toml`, every result is first checked for the same semantic output, and each task and input gets three unscored and twelve scored rounds, reported as medians of paired samples, not timed during a build. Writing a hand-built table without an index checks duplicate keys with a per-write hash set, while parsed tables and those built with `insert` carry an index and skip it.

```sh
python3 tools/stdlib/toml/prepare_community.py --archive /tmp/toml-jai.tar.gz --output /tmp/toml-imports
python3 tools/stdlib/toml/build_rust.py --target-dir /tmp/toml-target --receipt /tmp/toml-rust.json
python3 tools/stdlib/toml/workloads.py --output /tmp/toml-inputs
python3 benchmarks/compare/toml/measure.py --scratch /tmp/toml-bench --jaic /path/to/jaic \
  --community-dir /tmp/toml-imports --community-archive /tmp/toml-jai.tar.gz --build
python3 benchmarks/compare/toml/measure.py --scratch /tmp/toml-bench --rust /tmp/toml-target/release/examples/toml-rust \
  --rust-receipt /tmp/toml-rust.json --workloads /tmp/toml-inputs --invalid-workloads /tmp/toml-inputs/invalid --verify-only
```

Replace `--verify-only` with `--pilot`, then `--freeze-plan` and `--batch-plan <plan> --run` for a full comparison. `benchmarks/compare/toml/formatter_batch.jai <file> <iterations>` times the `jaifmt` load.
