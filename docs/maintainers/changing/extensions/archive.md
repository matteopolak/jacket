# Changing Archive

Notes for changing the code behind [Archive](../../../extensions/archive.md).

`module.jai` holds the public API and ownership rules. `zip.jai` validates ZIP records, `tar.jai` interprets TAR metadata, `write.jai` encodes both formats and `extract.jai` handles filesystem containment.

- Keep arithmetic range checks before slices and allocations.
- Add malformed-input and `Tally` allocation-count tests before changing parser behavior.
- Incremental DEFLATE belongs in Deflate before Archive can expose it.

Tests that touch files (`tests/extraction.jai`, `tests/conformance.jai`, `tests/io-writer.jai`) are skipped on wasm; everything else runs under `jacket test --interp -- -os=wasm`. In `tests/extraction.jai`, tests that expect files on disk run only on macOS and Linux, and Windows runs `extract_unsupported` instead.

Fetch the Go fixtures into `target/archive-conformance/` (`tools/portable/build_portable.py data` fetches them too), then test.

```sh
export PYTHONPATH=tools
python3 tools/conformance/archive/fetch.py
jacket test --path stdlib/Extensions/Archive
python3 tools/conformance/archive/differential.py          # add --bench for the Python comparison
```

The pinned download contains [Go's ZIP/TAR fixture directories](https://github.com/golang/go/tree/go1.23.0/src/archive), covered by Go's BSD license. Only fixture files are unpacked, into `target/`.

- `tests/conformance.jai` records expected errors, entry counts and aggregate payload checksums per archive.
- `test-badbase.zip` is rejected for its incorrect directory size. Go tolerates it.
- Sparse TAR and the bzip2-wrapped fixture are excluded, as are PNG and text payload resources.
- The Python differential test checks content and names in both directions, including forced ZIP64 streaming descriptors and fractional pax times.
- The benchmark compares in-memory indexing and filesystem extraction of identical archives. Build and input loading are outside the timed region.

Dependencies:

- `Extensions/Deflate` for raw DEFLATE, gzip and CRC-32.
- `Extensions/Hash_Map` for extraction preflight.
- `Unicode` for strict UTF-8, and `Sort` for overlap validation.
- POSIX directory-relative filesystem operations for extraction.
- Python's standard library and `tools/toolkit/download.py` for conformance fetching, differential validation and benchmark comparison.

Run benchmarks with `jacket bench --path stdlib/Extensions/Archive`. Cases live in `benches/`: setup goes before the `for b` loop, and inputs and results use `black_box`. Prepare the shared ZIP and TAR payloads with `PYTHONPATH=tools python3 tools/portable/build_portable.py data`. Indexing and extraction are separate cases, and extraction includes removing its output after each sample.
