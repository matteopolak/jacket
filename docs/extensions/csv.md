# Csv

`Extensions/Csv` reads and writes RFC 4180 records in bounded memory and generates codecs for your structs at compile time. `from_csv` decodes a whole document into structs and `to_csv` writes them, while a `Csv_Reader` goes record by record for documents that shouldn't be held in full:

```jai
#import "Basic";
#import "Extensions/Csv";

Person :: struct {
    name: string; @Csv(name="full-name")
    age: int;
    nickname: *string;
}

main :: () {
    text := "full-name,age,nickname\r\n\"Lovelace, Ada\",36,\r\n";

    people, error := from_csv(Person, text, .{ header = true });
    assert(error.kind == .NONE);
    print("% % %\n", people[0].name, people[0].age, people[0].nickname);

    output, _ := to_csv(people, .{ line_ending = .LF });
    print("%", output);
    free(output);
    free_csv(*people);

    reader := csv_reader(cast([] u8) "a,b\n1,\"2\n3\"\nx,\"y", .{});
    defer free(*reader);
    while true {
        fields, present, failure := next(*reader);
        if !present {
            print("% at line %, column %\n", failure.kind, failure.line, failure.column);
            break;
        }
        print("% %\n", fields.count, fields);
    }
}
```

```text
Lovelace, Ada 36 null
full-name,age,nickname
"Lovelace, Ada",36,
2 ["a", "b"]
2 ["1", "2\n3"]
QUOTE at line 4, column 5
```

Delimiter and quote are single ASCII bytes, input may end lines with LF, CRLF or CR, and a leading UTF-8 BOM is skipped. Text is bytes, with no conversion or normalisation.

## Reading records

`csv_reader(bytes, options)` borrows the input and keeps one decoded record in storage it reuses, so the fields and their array are only valid until the next `next`, which returns the fields, whether there was a record and a `Csv_Error`. `copy(fields)` makes an owned `Csv_Record`, released by `free_csv(*record)`. A final newline doesn't make another record and a blank line is one empty field. In header mode the first record is kept in `reader.header` and duplicate names are rejected. The reader's own storage comes from the allocator current when it was made and `free(*reader)` releases it, while `next(*reader,, temp)` only moves the decoded row elsewhere. A reader is also iterable, `for person, index: reader`, and `reader.error` afterwards says why the loop ended, `.NONE` being the end of the input.

For input that arrives in pieces, pass a `Csv_Source`, which is Json's source type: `fill(data, buffer)` writes into the buffer and returns the byte count, zero at the end, with an empty error string. A nonempty error, a negative count or one larger than the buffer is `SOURCE`.

```jai fragment
reader := csv_reader(Csv_Source.{ *state, fill }, .{ header = true });
```

Tokens may be split at any byte. The reader reads into a window of its own, 8192 bytes at first and larger once a record needs it, allocated at the first read, and it neither closes nor frees the source, so memory stays bounded by one record, its field metadata, the header and one window.

## Typed rows

`csv_reader(Person, input_or_source, options)` makes a `Csv_Reader(Person)` whose `next` returns a `Person`, and `from_csv` and `write_csv(*builder, rows, options)` use the same mapping. Without a header, fields follow declaration order, skipping constants and `@Csv(skip)` members. With one, each member is found by name (or `@Csv(name="...")`) on the first row and later rows read by column number, so a missing column fails with `HEADER` on the first row rather than on a document with only a header, and extra columns are allowed.

Integers are range-checked, floats keep round-trip precision when written, booleans are `true` and `false` and strings are owned. A pointer to one of these is optional, an empty cell becoming null, while an empty cell for a plain number fails. Declared initializers survive a failure before their field is read. `free_csv(*row)` releases decoded values and optional pointers and leaves skipped fields to you.

Plain integers of up to 18 digits and short decimals without an exponent are parsed in place, and anything else goes through `string_to_int` or `string_to_float`, with the same result.

## Options

`Csv_Options` defaults to a comma, a double quote, no header, no trimming, strict quotes, any row width and CRLF output.

- `lax_quotes` takes quotes inside an unquoted field literally, as Python's `csv` does, though text after a closing quote is still an error.
- `trim` strips spaces and tabs from unquoted fields and accepts them after a closing quote; quoted whitespace is data.
- `require_equal_width` holds every record, the header included, to the first one's width.
- `borrow` makes a typed row's strings slices of the input where the field needed no unquoting, saving an allocation per string. The input must be a slice (a source fails with `OPTIONS`) and outlive the rows, which must not go through `free_csv(*row)`; decode into `temp` or an arena and reset it, or use `free_csv(*reader, *row)`, which frees only the copies and optional pointers. Untyped records are borrowed already.

| Limit | Default | Counts |
| --- | --- | --- |
| `max_field_bytes` | 1 MiB | decoded bytes |
| `max_fields` | 16384 | fields per record |
| `max_record_bytes` | 16 MiB | bytes as written, delimiters, quotes and line ending included, the BOM not |

Limits are nonnegative, with a positive field count and record size. Trimming may discard leading whitespace before the field limit applies, though the record limit still bounds it. Delimiter and quote must differ and can't be NUL, CR, LF or non-ASCII.

## Errors

A `Csv_Error` has a kind, a static message, a byte offset, and a line and byte column from 1, with CRLF counting once, also inside quotes; typed errors add `column_name`. The kinds are `OPTIONS`, `QUOTE`, `FIELD_LIMIT`, `FIELD_COUNT`, `RECORD_LIMIT`, `WIDTH`, `SOURCE`, `TYPE` and `HEADER`. No error owns storage, names from the header last until the reader is freed and the end of input is `present = false` with `NONE`. A failure ends that reader.

## Writing

`write_csv(*builder, fields, options)` validates before appending, quotes fields containing the delimiter, a quote, CR or LF (and surrounding space when `trim` is on), doubles quotes and ends lines with `line_ending`, `CRLF`, `LF` or `CR`. An empty record array is rejected and one empty field is an empty line. Writing typed rows emits a header then each struct, so a failure can leave earlier records in the builder.

## Compared with rluba/jai-csv

| | Csv | [rluba/jai-csv](https://github.com/rluba/jai-csv) |
| --- | --- | --- |
| Record reader | yes | no; `csv_consume_col` per field |
| Input | slice, or `Csv_Source` chunks | whole input at once |
| Line endings | LF, CRLF and CR | LF only (a `\r` stays in an unquoted last field and fails a quoted one) |
| BOM | skipped | kept in the first field |
| Errors | `Csv_Error` with kind, offset, line and column | log messages only |
| Limits | field size, field count, record size | none |
| Typed rows | strings, integers, floats, bools, optional pointers; rename and skip notes | `csv_parse`: strings, integers and floats |
| Writing | record and typed row writers | escaping only (`csv_escape`, `append_csv_escaped`) |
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

`benchmarks/compare/csv` reads two files of about 50 MB and a million rows and writes 100,000 records, "quoted" repeating a row with a quoted comma and doubled quotes and "plain" having varied ids, names, numbers and notes with a quoted comma in one row of twenty. The files end lines with LF so jai-csv can read them, and both libraries have to give the same counts, rows and bytes before timing starts. jai-csv "records" calls `csv_consume_col` per field and "typed" uses `csv_parse` into the same struct without the `bool` column, and `jacket_borrow` is Csv with `borrow = true`.
