# Changing Csv

Notes for changing the code behind [Csv](../../../extensions/csv.md).

The record parser, options and writer are in `module.jai`; scalar conversions and typed ownership in `typed.jai`. `generate.jai` emits per-struct field accesses through `#insert` and reads `@csv(name=...)` and `@csv(skip)` with the option reader that Json and Toml share.

- A new field type extends the supported-type check, scalar codec, freer and regression tests together.
- Dependencies are Basic, String, Compiler, Json and Extensions/Hash_Map.

### Tests and benchmarks

```sh
PYTHONPATH=tools python3 tools/portable/build_portable.py data
PYTHONPATH=tools python3 tools/portable/build_portable.py bench csv
jacket test --path stdlib/Extensions/Csv
jacket test --path stdlib/Extensions/Csv --interp
jacket bench --path stdlib/Extensions/Csv
PYTHONPATH=tools python3 tools/conformance/csv/bench.py
```

- The data step runs `tools/conformance/csv/fetch.py`, which verifies a pinned csv-spectrum archive and extracts its fixtures under `target/csv-conformance`. At the pinned revision `location_coordinates.json` gives a different phone number than its CSV, so `fetch.py` corrects that value. The bench step writes a CSV of about 50 MB beside them.
- `JACKET_OUTPUT_DIR` relocates fixtures and output; `XDG_CACHE_HOME` relocates the download cache.
- `benches/bench.jai` reads the same two files as the comparison ("quoted" is `bench.csv`, "plain" is built in memory) and gives chunked sources 4096 bytes at a time. Compare builds with `jacket bench --samples 10`, alternating old and new on a quiet machine, and compare medians. Chunked and trimmed input should run at slice speed.
- Unit tests cover strict rejection, lax quotes, limits, round trips, chunk boundaries, typed conversions and allocation balance.

### The block scanner

`read_record_fast` reads a record at a time. `load_block` (`Extensions/SIMD`) gives every 64 bytes of the window two bitmasks: bytes that end an unquoted field (delimiter, CR, LF, and the quote unless `lax_quotes`) and bytes that end a quoted run (quote, CR, LF). `scan_from` takes the next set bit with a trailing-zero count, so a field costs one bit scan, and one block serves about six fields. Masks are cached per block and dropped when a chunked source refills the window.

The simdcsv prefix XOR of the quote mask is not used: it assumes well-formed quotes, and the reader must report quote errors by position, honour `lax_quotes` and stop at the exact byte of a limit. A 16-byte vector scan per field was slower (about 130 ms against 85 ms for records), because fields average ten bytes.

- The fast path takes every record that fits the window, for slices, chunked sources and `trim`.
- A field is a view of the window, or is decoded into the reused buffer when it holds doubled quotes.
- With `trim`, the scan skips spaces and tabs exactly as the byte path does.
- The fast path changes the reader only once the whole record is read and within its limits. Anything else (a quote error, a limit, EOF inside quotes) makes `read_record` read the record again byte by byte, which reports the error.

### Chunked sources in the fast path

- When the scan reaches the window's end before the record's, `grow_window` moves the record to the window's start (`Memory.copy`) and asks the source for more until the record's part has doubled, so one-byte pieces cost a few scans, not one per byte. Then the record is scanned again.
- A record that fills the window gets a window at least twice its size so far, so any record up to `max_record_bytes` takes the fast path. The window keeps that size and stays within about twice the record limit.
- A window ending inside a block (fewer than `SHORT_BLOCK` bytes left) gets its masks from the `stops` table byte by byte.
- A source that fails during a refill is reported by the byte path, where `fill_to` reaches the window's end, so positions and earlier records match a byte-by-byte read.

### Error positions

A reader keeps the line number and where the line began, advanced at line breaks (CRLF once); nothing is tracked per byte or field. A typed error that needs a field's position calls `field_position`, which rescans the record and counts line breaks inside earlier quoted fields. Only a record read byte by byte records each field's position in a `Csv_Cell`. The writer checks each field once, sizes the record exactly and builds it in place.

### Testing the scanner

Change `read_record_fast`, `read_quoted_fast`, `field_position`, `read_field`, `span` and `take` together. `Csv_Core.bytewise` makes a reader take every record byte by byte; the tests use it as the reference.

- `tests/scanner.jai` puts every byte class on each side of a block boundary and compares the block scanner with the byte reader on slices and on chunks of 1, 5, 63, 64, 65, 8192 and 100000 bytes: random documents and byte soup, with and without `trim`, sources that fail after every byte count, typed errors after quoted line breaks, and records longer than the window.
- The chunk and limit tests in `tests/streaming.jai` compare the two byte for byte, error positions included.
