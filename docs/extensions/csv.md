# Csv

`#import "Extensions/Csv";` reads and writes RFC 4180 records with bounded memory, and generates codecs for structs at compile time.

- Delimiter and quote are single ASCII bytes.
- LF, CRLF and CR line endings are accepted on input.
- An initial UTF-8 BOM is skipped.

## Reading records

```jai
r := csv_reader(cast([] u8) "name,age\r\nAda,36\r\n", .{header = true});
defer csv_reader_free(*r);
fields, present, error := csv_next(*r);
assert(present && error.kind == .NONE && fields[0] == "Ada");
```

- The reader keeps one decoded record in reusable storage. The fields and their array are views that stay valid until the next call.
- `csv_record_copy` makes independent strings and an array. Release them with `csv_record_free`.
- The input slice stays borrowed.
- A final newline does not produce another record. An actual blank line is one empty field.
- Header mode keeps a copy of the first record in `reader.header` and rejects duplicate names.
- A reader's own storage (header, column map, buffers) comes from the allocator that was current when the reader was created. `csv_reader_free` releases it with that allocator. A call like `csv_next(*r,, temp)` only moves the decoded row to another allocator.

### Chunked input

`Csv_Source` is an alias of Json's source type: `fill(data: *void, buffer: [] u8) -> s64, string`. Fill the supplied buffer and return the byte count (zero for EOF) and an empty error string on success. A nonempty error, a negative count or a count larger than the buffer gives `SOURCE`. Reusing Json's type avoids a second callback convention, because Deflate has no chunked input interface.

```jai,ignore
r := csv_reader(Csv_Source.{*state, fill}, .{header = true});
```

- The reader handles tokens split at any byte boundary.
- It requests bytes into its own window: 8192 bytes at first, and larger once a record needs more room.
- It neither closes nor frees the source.
- Memory is bounded by one record, field metadata, the optional header and one window. The complete input is never gathered.
- The window is allocated at the first read and released by `csv_reader_free`.

## Options

`Csv_Options` defaults to a comma, a double quote, no header, no trimming, strict quotes, unconstrained row width and CRLF output.

- **`lax_quotes = true`.** Quotes inside unquoted fields are taken literally, which matches Python csv's default handling of those fields. Strict quotes are the default because stray quotes usually mean damaged data. Text after a closing quote is an error either way.
- **`trim = true`.** Strips ASCII spaces and tabs from unquoted fields and accepts them after a closing quote. Quoted whitespace stays data.
- **`require_equal_width`.** Compares every record with the first record, including a header.
- **`borrow = true`.** A typed row's strings (and the strings behind its `*string` members) become slices of the input when the field needed no unquoting. They are copies when the field had doubled quotes. This saves one allocation per string field.
  - It needs a slice input. `csv_reader(Row, source, ...)` with `borrow` fails with `OPTIONS`, because a chunk buffer is reused.
  - Untyped records are borrowed already, so the option changes nothing there.
  - The input must outlive the rows.
  - Do not pass a borrowed row to `csv_row_free(*row)`. Decode into `temp` or an arena and reset that, or release a row with `csv_row_free(*reader, *row)`, which frees only the optional pointers.

```jai
reader := csv_reader(Person, input, .{header = true, borrow = true});
defer csv_reader_free(*reader);
person, present, error := csv_next(*reader,, temp);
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
- Trimming can discard leading whitespace before the decoded-field limit applies. The record limit still bounds that work.
- Delimiter and quote must differ and cannot be NUL, CR, LF or non-ASCII.
- Input is UTF-8 bytes. No encoding conversion or Unicode normalization happens.

## Errors

`Csv_Error` holds a kind, a static message, a zero-based byte offset, and a one-based line and byte column. CRLF counts as one line break, including inside quotes. Typed errors also name the column.

- Error text is borrowed. Column names taken from the header last until the reader is freed. No error owns storage.
- EOF is `present = false` with `NONE`.
- A failure is terminal for that reader.

Kinds are `OPTIONS`, `QUOTE`, `FIELD_LIMIT`, `FIELD_COUNT`, `RECORD_LIMIT`, `WIDTH`, `SOURCE`, `TYPE` and `HEADER`.

## Writing records

`csv_write_record(*builder, fields, options)` validates before appending.

- It quotes fields that contain the delimiter, quote, CR or LF, and doubles quotes.
- It protects surrounding whitespace when trimming is enabled.
- `line_ending` selects `CRLF`, `LF` or `CR`.
- An empty record array is rejected. One empty field is written as an empty line.

## Typed rows

```jai
Person :: struct {
    name: string; @csv(name=full-name)
    age: int;
    nickname: *string;
    local: int; @csv(skip)
}
r := csv_reader(Person, cast([] u8) "full-name,age,nickname\nAda,36,\n", .{header = true});
defer csv_reader_free(*r);
person, present, error := csv_next(*r);
assert(present && error.kind == .NONE && person.nickname == null);
csv_row_free(*person);
```

The row type belongs to the reader. `Csv_Reader(Row)` is made by `csv_reader(Row, input, options)` or `csv_reader(Row, source, options)`, and `csv_next(*r)` then returns `Row, bool, Csv_Error`. A reader without a row type (`Csv_Reader`, which is `Csv_Reader(void)`) returns `[] string, bool, Csv_Error`. `csv_reader_free` and the writers work for both.

A reader is also iterable. `reader.error` says afterwards why the loop ended (`.NONE` at the end of the input):

```jai
for person, index: r {
    defer csv_row_free(*person);
    print("%: %\n", index, person.name);
}
if r.error.kind != .NONE print("%\n", r.error.message);
```

`Csv_Reader(Row)` wraps the untyped parser state (`Csv_Core`) through `#as using`, so its fields (`error`, `header`, `options`) read the same on both kinds.

### Matching fields to columns

- Without a header, fields follow declaration order, excluding constants and skipped members.
- With a header, the reader looks each member up in a hash map once, when it reads the first row. Every later row reads by column number.
- A member missing from the header fails with `HEADER` on the first row, not on a header-only document.
- Extra columns are permitted. Missing required columns are errors.

### Field types

- Integers are range-checked.
- Floats keep round-trip precision when written.
- Booleans use `true` and `false`.
- Decoded strings are owned.
- Pointers to these scalar types are optional. An empty cell becomes null. An empty cell for a nonoptional number fails.
- Declared initializers are preserved when a failure occurs before a field is read. `csv_row_free` leaves default storage alone and resets decoded members.

`read_cell` decodes each member from its field's bytes. Plain integers (up to 18 digits) and short plain decimals (up to 15 digits for `float64`, 7 for `float32`, no exponent) are parsed in place. Anything else goes to `string_to_int` or `string_to_float`: white space, a value near the type's limits, an exponent, `inf`. Both routes give the same result, and `numbers_read_like_the_general_readers` checks it.

### Writing rows

`csv_write_rows(*builder, rows, options)` always emits a header, then the structs. It appends records one at a time, so a failure can leave earlier records in the builder. Release each typed value and optional pointer with `csv_row_free`. Skipped fields stay with the caller.

## Comparing with other libraries

`benchmarks/compare/csv/benches/csv.jai` runs Csv and [rluba/jai-csv](https://github.com/rluba/jai-csv) on two files of about 50 MB with a million rows each, and on 100,000 records written. Run it with `tools/bench/library_compare.py csv` (see [library comparisons](../tools/library-comparisons.md)). The files use LF endings so jai-csv can read them.

- **"Quoted"** repeats one row of an integer, a quoted name with a comma, a float, a bool and a quoted field with doubled quotes.
- **"Plain"** is closer to exported data: varied ids, names, numbers and notes, with one row in twenty holding a quoted name with a comma.
- Both libraries must produce the same counts, rows and written bytes before the timer starts.

jai-csv has no record reader, so "records" calls its `csv_consume_col` per field. "Typed" uses `csv_parse` into the same struct without the `bool` column, which jai-csv cannot read.

jai-csv does less than Csv:

| | jai-csv | Csv |
| --- | --- | --- |
| Position tracking | none | kind, offset, line and column |
| Limits | none | field, field-count and record limits |
| Input | whole input at once | streams `Csv_Source` chunks |
| Line endings | LF only (`\r` stays in the last field) | LF, CRLF and CR |
| BOM | kept in the first field | skipped |
| Errors | log messages only | `Csv_Error` |
| Writing | no record writer | record and typed row writers |
| Typed rows | `csv_parse` | rename and skip notes, lax quotes |

On the csv-spectrum cases, Csv matches all twelve. It reads the stray-quote `location_coordinates` with `lax_quotes`. jai-csv, read through `csv_consume_col`, fails on the quote errors of `empty_crlf` and `location_coordinates` and leaves `\r` in the last field of the CRLF cases.

## Changing it

The record parser, options and writer live in `module.jai`. Scalar conversions and typed ownership live in `typed.jai`. `generate.jai` emits per-struct field accesses through `#insert`, and reuses the shared derive-note splitter for `@csv(name=...)` and `@csv(skip)`.

- When you add a field type, extend the supported-type check, scalar codec, freer and regression tests together.
- Dependencies are Basic, String, Compiler, Json and Extensions/Hash_Map. There are no external runtime libraries.

### Tests and benchmarks

```sh
PYTHONPATH=tools python3 tools/portable/build_portable.py data
PYTHONPATH=tools python3 tools/portable/build_portable.py bench csv
jacket test --path stdlib/Extensions/Csv
jacket test --path stdlib/Extensions/Csv --interp
jacket bench --path stdlib/Extensions/Csv
PYTHONPATH=tools python3 tools/csv_conformance/bench.py
```

- The portable data step calls `tools/csv_conformance/fetch.py`. It verifies a pinned csv-spectrum archive and extracts CSV and JSON fixtures under `target/csv-conformance`. The bench step writes a CSV of about 50 MB beside them.
- `JACKET_OUTPUT_DIR` relocates fixtures and output. `XDG_CACHE_HOME` relocates the download cache.
- Benchmarks are in `benches/bench.jai`. It reads the same two files of a million rows as the comparison above ("quoted" is `bench.csv`, "plain" is built in memory) and gives chunked sources 4096 bytes at a time. Run it with `jacket bench --samples 10`, alternating old and new builds on a quiet machine, and compare medians. Chunked and trimmed input should run at slice speed. Typed rows spend most of their time decoding members, not scanning.
- The spectrum test compares all twelve CSV and JSON pairs with no skipped cases. At the pinned revision, `location_coordinates.json` gives a different phone number than its CSV, so `fetch.py` corrects that one value.
- Unit tests cover strict rejection, lax quotes, limits, round trips, chunk boundaries, typed conversions and allocation balance.

### The block scanner

A slice input is read a record at a time by `read_record_fast`. Every 64 bytes of the window get two bitmasks from `load_block` (`Extensions/SIMD`, one 64-byte compare per byte class):

- the bytes that end an unquoted field: delimiter, CR, LF, and the quote unless `lax_quotes`,
- the bytes that end a quoted run: quote, CR, LF.

`scan_from` takes the next set bit with a count of trailing zeros. A field costs one bit scan instead of a loop over its bytes, and one block serves about six fields. The masks are cached per block and dropped when a chunked source refills its window.

The simdcsv-style prefix XOR of the quote mask is not used. It assumes well-formed quotes, and the reader must also report quote errors by position, honour `lax_quotes` and stop at the exact byte of a limit. Following the quote state field by field gives the speed without those exceptions. A vector scan that read 16 bytes per field was slower (about 130 ms against 85 ms for records), because fields average ten bytes.

The fast path takes every record that fits the window, for a slice, a chunked source and `trim` alike.

- A field is a view of the window, or is decoded into the reused buffer when it holds doubled quotes.
- With `trim`, the scan skips spaces and tabs before an unquoted field and after a closing quote, and cuts them off the end of an unquoted one, exactly as the byte path does.
- The fast path leaves the reader untouched until the whole record is read and within its limits. Anything else (a quote error, a limit, EOF inside quotes) makes `read_record` read the record again byte by byte, which also reports the error.

### Chunked sources in the fast path

A chunked source gives the fast path a window that holds the whole record.

- When the scan reaches the window's end before the record's, `grow_window` moves the record to the window's start (`Memory.copy`, which handles overlap). It asks the source for more until the record's part has doubled, so a source of one-byte pieces costs a few scans, not one per byte. Then the record is scanned again.
- A record that fills the window gets a larger window, at least twice its size so far. A record of any length up to `max_record_bytes` is therefore read by the fast path. The window keeps the larger size afterwards and stays within about twice the record limit.
- A window that ends inside a block (fewer than `SHORT_BLOCK` bytes left) gets its masks from the `stops` table byte by byte instead of 64 lanes of compares.
- The fields of a chunked record are views of the window, valid until the next call like any record.
- A source that fails during that refill is not reported at once. The byte path reads the record again, and `fill_to` reports the failure where it reaches the window's end. The position and the records before it are those of a byte-by-byte read.

### Error positions

Line and column are not tracked per byte or per field. A reader keeps the line number and where the line began, advanced at line breaks (CRLF counts once). The block scanner keeps nothing per field either. A typed error that needs a field's position calls `field_position`, which scans the record again from its start and counts the line breaks inside the quoted fields before it. Only a record read byte by byte records each field's position in a `Csv_Cell`.

The writer checks each field once, sizes the record exactly and builds it in place in the builder.

### Testing the scanner

Change `read_record_fast`, `read_quoted_fast`, `field_position`, `read_field`, `span` and `take` together. `Csv_Core.bytewise` makes a reader take every record byte by byte, and the tests use it as the reference.

- `tests/scanner.jai` puts every byte class on each side of a block boundary. It compares the block scanner with the byte-by-byte reader on slices and on chunks of 1, 5, 63, 64, 65, 8192 and 100000 bytes. It uses random documents and random byte soup, with and without `trim`, over sources that fail after every byte count, and for typed errors after quoted line breaks, including records longer than the window.
- The chunk and limit tests in `tests/streaming.jai` compare the two byte for byte, including error positions.
