# Csv

`#import "Extensions/Csv";` reads and writes RFC 4180 records with bounded memory, and generates codecs for structs at compile time. Delimiter and quote are single ASCII bytes. Input may use LF, CRLF or CR line endings, and an initial UTF-8 BOM is skipped.

## Compared with other libraries

| | Csv | [rluba/jai-csv](https://github.com/rluba/jai-csv) |
| --- | --- | --- |
| Record reader | yes | no; `csv_consume_col` per field |
| Input | slice, or `Csv_Source` chunks | whole input at once |
| Line endings | LF, CRLF and CR | LF only (`\r` stays in the last field) |
| BOM | skipped | kept in the first field |
| Errors | `Csv_Error` with kind, offset, line and column | log messages only |
| Limits | field size, field count, record size | none |
| Typed rows | strings, integers, floats, bools, optional pointers; rename and skip notes | `csv_parse`: strings, integers and floats |
| Writing | record and typed row writers | none |
| csv-spectrum (12 cases) | all pass (`location_coordinates` with `lax_quotes`) | fails `empty_crlf` and `location_coordinates`; leaves `\r` in CRLF cases |

<!-- bench-results:csv -->
| Workload | jacket | jacket_borrow | jaicsv |
| --- | --- | --- | --- |
| records | 47.2 ms | n/a | 78.7 ms 1.67x |
| typed | 76.9 ms | 68.5 ms 0.89x | 120 ms 1.56x |
| write | 6.84 ms | n/a | 7.84 ms 1.15x |
| records_plain | 31.5 ms | n/a | 52.9 ms 1.68x |
| typed_plain | 62.6 ms | 40 ms 0.64x | 100 ms 1.60x |

Time per iteration; the ratio is to jacket, lower is faster. Apple M5, 16 GB, macOS 27.2; 2026-12-02; jacket f93816aee; `library_compare.py csv --libraries jacket,jacket_borrow,jaicsv`.
<!-- /bench-results:csv -->

`benchmarks/compare/csv` reads two files of about 50 MB and a million rows, and writes 100,000 records. "Quoted" repeats one row with a quoted comma and doubled quotes; "plain" has varied ids, names, numbers and notes, with a quoted comma in one row of twenty. The files use LF endings so jai-csv can read them, and both libraries must produce the same counts, rows and bytes before the timer starts. jai-csv "records" calls `csv_consume_col` per field; "typed" uses `csv_parse` into the same struct without the `bool` column. `jacket_borrow` is Csv with `borrow = true`. See [library comparisons](../tools/library-comparisons.md).

## Reading records

```jai
r := csv_reader(cast([] u8) "name,age\r\nAda,36\r\n", .{header = true});
defer free(*r);
fields, present, error := next(*r);
assert(present && error.kind == .NONE && fields[0] == "Ada");
```

- The reader keeps one decoded record in reusable storage. Fields and their array are views valid until the next call; `copy(fields)` makes an owned `Csv_Record`, released with `free_csv(*record)`.
- The input slice stays borrowed.
- A final newline does not produce another record. A blank line is one empty field.
- Header mode keeps a copy of the first record in `reader.header` and rejects duplicate names.
- The reader's own storage (header, column map, buffers) comes from the allocator current at creation and is released by `free(*reader)`. `next(*r,, temp)` only moves the decoded row to another allocator.

### Chunked input

`Csv_Source` is Json's source type: `fill(data: *void, buffer: [] u8) -> s64, string`. Fill the buffer and return the byte count (zero for EOF) and an empty error string. A nonempty error, a negative count or a count larger than the buffer gives `SOURCE`.

```jai,ignore
r := csv_reader(Csv_Source.{*state, fill}, .{header = true});
```

- Tokens may be split at any byte boundary.
- The reader reads into its own window: 8192 bytes at first, larger once a record needs more. The window is allocated at the first read and released by `free(*reader)`.
- It neither closes nor frees the source.
- Memory is bounded by one record, field metadata, the optional header and one window; the input is never gathered.

## Options

`Csv_Options` defaults to a comma, a double quote, no header, no trimming, strict quotes, any row width and CRLF output.

- **`lax_quotes = true`** takes quotes inside unquoted fields literally, as Python csv does. Text after a closing quote is an error either way.
- **`trim = true`** strips ASCII spaces and tabs from unquoted fields and accepts them after a closing quote. Quoted whitespace stays data.
- **`require_equal_width`** compares every record, the header included, with the first.
- **`borrow = true`** makes a typed row's strings (and the strings behind its `*string` members) slices of the input when the field needed no unquoting, saving one allocation per string field.
  - It needs a slice input; `csv_reader(Row, source, ...)` with `borrow` fails with `OPTIONS`.
  - Untyped records are borrowed already.
  - The input must outlive the rows. Do not pass a borrowed row to `free_csv(*row)`: decode into `temp` or an arena and reset that, or use `free_csv(*reader, *row)`, which frees the optional pointers and the strings that were copied (a field with doubled quotes), and leaves the slices.

```jai
reader := csv_reader(Person, input, .{header = true, borrow = true});
defer free(*reader);
person, present, error := next(*reader,, temp);
// person.name points into `input`
reset_temporary_storage();
```

### Limits

| Limit | Default | Counts |
| --- | --- | --- |
| `max_field_bytes` | `1 << 20` | Decoded bytes |
| `max_fields` | `16384` | Fields per record |
| `max_record_bytes` | `16 << 20` | Wire bytes, including delimiters, quotes and the line ending, excluding the initial BOM |

- Limits must be nonnegative, with a positive field count and record size.
- Trimming can discard leading whitespace before the field limit applies; the record limit still bounds that work.
- Delimiter and quote must differ and cannot be NUL, CR, LF or non-ASCII.
- Input is UTF-8 bytes, with no encoding conversion or normalization.

## Errors

`Csv_Error` holds a kind, a static message, a zero-based byte offset, and a one-based line and byte column. CRLF counts as one line break, also inside quotes. Typed errors also name the column. Kinds are `OPTIONS`, `QUOTE`, `FIELD_LIMIT`, `FIELD_COUNT`, `RECORD_LIMIT`, `WIDTH`, `SOURCE`, `TYPE` and `HEADER`.

- No error owns storage. Column names from the header last until the reader is freed.
- EOF is `present = false` with `NONE`.
- A failure is terminal for that reader.

## Writing records

`write_csv(*builder, fields, options)` validates before appending. It quotes fields that contain the delimiter, quote, CR or LF, doubles quotes, and protects surrounding whitespace when trimming is on. `line_ending` selects `CRLF`, `LF` or `CR`. An empty record array is rejected; one empty field is written as an empty line.

## Typed rows

```jai
Person :: struct {
    name: string; @csv(name=full-name)
    age: int;
    nickname: *string;
    local: int; @csv(skip)
}
r := csv_reader(Person, cast([] u8) "full-name,age,nickname\nAda,36,\n", .{header = true});
defer free(*r);
person, present, error := next(*r);
assert(present && error.kind == .NONE && person.nickname == null);
free_csv(*person);
```

`csv_reader(Row, input_or_source, options)` makes a `Csv_Reader(Row)`, whose `next(*r)` returns `Row, bool, Csv_Error`. A reader without a row type (`Csv_Reader`, which is `Csv_Reader(void)`) returns `[] string, bool, Csv_Error`. `free(*reader)` and the writers work for both. `Csv_Reader(Row)` wraps the untyped state (`Csv_Core`) through `#as using`, so `error`, `header` and `options` read the same on both.

A reader is iterable; `reader.error` says afterwards why the loop ended (`.NONE` at the end of the input):

```jai
for person, index: r {
    defer free_csv(*person);
    print("%: %\n", index, person.name);
}
if r.error.kind != .NONE print("%\n", r.error.message);
```

### Matching fields to columns

- Without a header, fields follow declaration order, excluding constants and skipped members.
- With a header, each member is looked up once, on the first row; later rows read by column number.
- A member missing from the header fails with `HEADER` on the first row, not on a header-only document.
- Extra columns are allowed.

### Field types

- Integers are range-checked. Floats keep round-trip precision when written. Booleans are `true` and `false`. Decoded strings are owned.
- Pointers to these scalar types are optional: an empty cell becomes null. An empty cell for a nonoptional number fails.
- Declared initializers stay when a failure comes before a field is read. `free_csv(*row)` leaves default storage alone and resets decoded members.

`read_cell` parses plain integers (up to 18 digits) and short plain decimals (up to 15 digits for `float64`, 7 for `float32`, no exponent) in place. Anything else (white space, values near the type's limits, exponents, `inf`) goes to `string_to_int` or `string_to_float`. Both give the same result; `numbers_read_like_the_general_readers` checks it.

### Writing rows

`write_csv(*builder, rows, options)` emits a header, then the structs, one record at a time, so a failure can leave earlier records in the builder. Release typed values and optional pointers with `free_csv(*row)`; skipped fields stay with the caller.

## Changing it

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
PYTHONPATH=tools python3 tools/csv_conformance/bench.py
```

- The data step runs `tools/csv_conformance/fetch.py`, which verifies a pinned csv-spectrum archive and extracts its fixtures under `target/csv-conformance`. At the pinned revision `location_coordinates.json` gives a different phone number than its CSV, so `fetch.py` corrects that value. The bench step writes a CSV of about 50 MB beside them.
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
