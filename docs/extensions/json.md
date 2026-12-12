# Json

`Extensions/Json` provides `to_json`, `from_json` and `free(*value, Json_Decoded)`, modelled on serde_json. Encoders and decoders for your types are generated at compile time from `Type_Info`. It builds for wasm. Shared rules are in the [README](README.md#conventions-of-io-tls-http-and-json).

## Compared with other libraries

| | Json | jaison | Contiguous |
| --- | --- | --- | --- |
| Codecs | generated per type at compile time | walks `Type_Info` on every call | writer generated at compile time |
| Input checking | strict RFC 8259, errors returned | not strict RFC 8259 | `assert` only |
| String escapes | decoded | decoded | not decoded |
| Errors with offset, line, column and path | yes | no | no |
| Surrogate pairs | yes | no | no |
| Absent told apart from `null` | yes (`Json_Maybe`) | no | no |
| Tagged unions | yes ([Variant](variant.md)) | no | no |
| Maps, `flatten` | yes | no | no |
| Depth and size limits | yes | no | no |
| Query-string decoding | yes | no | no |

<!-- bench-results:json -->
| Workload | jacket | borrow | jaison | contiguous |
| --- | --- | --- | --- | --- |
| decode_api | 105 us | 102 us 0.97x | 369 us 3.50x | 114 us 1.09x |
| decode_records | 5.27 ms | 5.23 ms 0.99x | 16.3 ms 3.08x | 5.75 ms 1.09x |
| decode_config | 53.2 us | 51.4 us 0.97x | 134 us 2.51x | n/a |
| decode_tree_api | 163 us | 123 us 0.76x | 330 us 2.03x | 225 us 1.38x |
| decode_tree_records | 8.8 ms | 5.88 ms 0.67x | 14.3 ms 1.62x | 10.9 ms 1.24x |
| encode_api | 35.3 us | n/a | 120 us 3.40x | 58.8 us 1.66x |
| encode_records | 2.75 ms | n/a | 8.25 ms 3.00x | 6.01 ms 2.19x |
| encode_config | 8 us | n/a | 24.2 us 3.02x | n/a |
| roundtrip_api | 148 us | 144 us 0.97x | 492 us 3.32x | 178 us 1.20x |
| decode_tree_config | 64.8 us | 56.4 us 0.87x | 129 us 1.98x | 4.8 ms 74.11x |

Time per iteration; the ratio is to jacket, lower is faster. Apple M5, 16 GB, macOS 27.2; 2026-12-02; jacket f93816aee; `library_compare.py json --libraries jacket,borrow,jaison,contiguous`.
<!-- /bench-results:json -->

`benchmarks/compare/json` decodes and encodes the same text and types with each library: a 69 KB API page, 20,000 telemetry records, and a configuration nested 100 deep. `borrow` is Json with `borrow = true`. See [library comparisons](../tools/library-comparisons.md).

## Encoding and decoding

```jai
User :: struct @json(rename_all=camelCase) {
    id: int;
    display_name: string;                       // "displayName"
    email: string;  @json(skip_serializing_if=empty,default)
    tags: [..] string;
}

text := to_json(user);                          // pretty = true indents
user, error := from_json(User, text);           // error.kind == .NONE on success
value, error2 := from_json(Json_Value, text);   // untyped tree
free(*user, Json_Decoded);                      // a Json_Value is freed with free(*value)
```

- `from_json($T, text, options)` returns `T, Json_Error`. The error has `kind`, `message`, `offset`, `line`, `column` and `path` (`tags[2]`) and owns nothing: `message` and `path` live in temporary storage, so there is nothing to free. `error_text(error)` renders it on one line; `json_path_text(error)` renders the path as jsonpath (`$.tags[2]`).
- `write_json(*builder, value)` encodes into a builder.
- Integers are exact over their range, `.OUT_OF_RANGE` otherwise. 128-bit integers are not supported.
- Floats print as the shortest round-trip string and decode correctly rounded. NaN and infinity encode as `null`.
- Supported types: strings, bools, enums (by name), arrays, pointers, nested and recursive structs, `Hash_Table` with string keys, `Json_Value` and `Variant`.
- Parsing is strict RFC 8259: no BOM, trailing commas, lone surrogates or bad UTF-8.
- A failed decode frees what it allocated and returns a default `T`.
- `free(*value, Json_Decoded)` is generated per type (`generate_freer`). The marker is the second argument because `free(*value)` for a struct of yours would reach `Basic`'s `free(*void)`. It skips fields that still hold their declared default and resets what it frees, so a second call is harmless. Call it only on decoded values.
- `Json_Source { data, fill }` supplies a document in pieces, gathered into one buffer before decoding. `Io.read_json` and the HTTP client's `read_json` build one, because Json does not import Io.

`Json_Options` has `max_depth` (256), `max_size` (1 GiB) and the [runtime options](#runtime-options).

### Untyped trees

`Json_Value` is the untyped tree. Build it with `json_null`, `json_bool`, `json_int` and the like, `json_push` and `json_set`. Read it with `json_get`, `json_at`, `json_count` and `json_as_*`. `json_remove` removes every member of a key and keeps the order.

`from_json($T, *tree, options)` decodes a parsed `Json_Value` (the whole document or one member from `json_get`) into `T`, with the same notes, options, errors and paths as text. Errors report offset 0, line 1, column 1.

`to_json_value(value)` returns the tree that parsing `to_json` would give, with invalid UTF-8 as U+FFFD. Use it to edit a value or store it with `json_set`.

The tree must outlive a `borrow` result and must not change while decoding.

### Hand-written decoders

A hand-written decoder drives a `Json_Reader`: `json_reader_init(*r, text)`, then the `json_read_*` and `json_begin_*` procedures (`json_read_number` gives a number's checked text), then `json_reader_error` on failure and `json_reader_free`. [Protobuf](protobuf.md)'s JSON mapping reads this way.

## Notes

| `@json(...)` | Where | Effect |
| --- | --- | --- |
| `rename=x`, `alias=y`, `rename_all=RULE` | member / struct | key name; extra accepted key; case rule (camelCase, snake_case, kebab-case, ...) |
| `skip`, `skip_serializing`, `skip_deserializing` | member | omit in one or both directions |
| `skip_serializing_if=empty\|zero\|null` | member | omit when empty, zero, null |
| `default` | member / struct | a missing field keeps its initializer |
| `flatten` | member | inline a struct member's fields |
| `with=name` | member | `T.name_encode(w, *field)` / `T.name_decode(r, *field)` declared inside the struct |
| `as_number` | enum member | encode as the number |
| `tag=k`, `content=c`, `untagged`, `tags=a,b` | Variant member | how a [Variant](variant.md) is tagged |
| `deny_unknown_fields`, `transparent` | struct | unknown keys are errors; one-field struct encodes as its field |

Member notes go after the member's `;`, struct notes before `{`. Mistakes are compile errors. A value holding commas or quotes may be a quoted JSON string, `@json(rename="a,b")`, with the escapes `\\`, `\"`, `\n`, `\r`, `\t` and `\uXXXX`.

### Runtime options

| `Json_Options` field | Default | Effect |
| --- | --- | --- |
| `deny_unknown_fields` | `false` | every struct denies unknown keys |
| `missing_fields_default` | `false` | a missing field keeps its initializer instead of `.MISSING_FIELD` |
| `duplicate_keys` | `.ERROR` | `.LAST` keeps the last value of a repeated key |
| `borrow` | `false` | strings without escapes (and `Json_Value` keys and numbers) are slices of the input |
| `scan` | `.AUTO` | which scanning path decodes; every path gives the same result |

`borrow` results point into the input, which must outlive them. Do not pass them to `free(*value, Json_Decoded)`; decode into an arena or `temp` (`from_json(T, text, .{ borrow = true },, temp)`) and reset that.

### Missing, null and set

`Json_Maybe(T)` has a `value` and a `state` of `.MISSING`, `.NULL` or `.SET`, telling a missing key, a `null` and a value apart. Encoding omits a `.MISSING` member.

## Variants

A [`Variant`](variant.md) is encoded by its live case, tagged with the case's field name (`circle`, or `s64` for the `s64_` case) run through `rename_all`.

| Form | Note | Text for `Circle{ radius = 1 }` |
| --- | --- | --- |
| externally tagged (default) | none | `{"circle":{"radius":1}}` |
| internally tagged | `@json(tag=kind)`, every case a struct | `{"kind":"circle","radius":1}` |
| adjacently tagged | `@json(tag=t,content=c)` | `{"t":"circle","c":{"radius":1}}` |
| untagged | `@json(untagged)`; default when every case is a scalar or enum of a different type (or `void`) | `{"radius":1}` |

- A `void` case is `null` when untagged, otherwise the tag alone: `"none"`, `{"kind":"none"}` or `{"t":"none"}`. `null` decodes to the `void` case in every form; a variant without one rejects `null`.
- An unset variant holds its first case, so a missing field decodes as that.
- `@json(tags=circle,rect)` names the tags in case order. An internal tag may appear anywhere in the object.
- An unknown tag is `.UNKNOWN_VARIANT`, which lists the choices; a missing tag is `.MISSING_FIELD`.
- An untagged variant tries each case in order and the first that decodes wins, so two cases of one type must be tagged.
- Variants may hold pointers to themselves. Bad notes are compile errors.

## Query and form text

`from_query($T, pairs)` and `from_param($T, text)` (`query.jai`) decode URL query and form pairs, and single strings, by the field types, with the same notes and errors. A repeated key fills an array field. The HTTP server's `Query`, `Form`, `Path` and `Params` use them.

```jai
Search :: struct @json(default) { q: string; limit := 20; tags: [..] string; }
search, error := from_query(Search, pairs);        // "?q=jai&tags=a&tags=b"
page, error2 := from_param(int, "42");
```

## Speed

The generated code is straight-line per struct and field, with no runtime type switch. Keys match by length, then by word compares against constants. Floats print with Schubfach and parse with Eisel-Lemire.

Vector scans (`Extensions/SIMD`) speed up escaping and string scanning. Texts of at least 256 bytes get a simdjson-style stage 1 index of string extents. Any anomaly falls back to the scalar reader, so errors are identical on every path. `Json_Options.scan` picks the path (`.AUTO`, `.SCALAR`, `.VECTOR` or `.INDEXED`) for tests and benchmarks that compare them, and `index_stats()` counts how the index fared.

`jacket bench --path stdlib/Extensions/Json` has a case per document, operation and scan mode. Fetch the real-world inputs first with `PYTHONPATH=tools python3 tools/dev/json_bench_data.py` (`tools/portable/build_portable.py data` runs it too).

## Credits

The attribute names and encoding rules are modelled on [serde](https://serde.rs) and [serde_json](https://github.com/serde-rs/json) (MIT OR Apache-2.0). Number parsing is the Eisel-Lemire algorithm and shortest printing is Schubfach, with tables built by the recipes the papers and the fast_float project describe. `tests/suite.jai` runs the cases of [JSONTestSuite](https://github.com/nst/JSONTestSuite) (MIT), vendored with its license in `tests/fixtures/JSONTestSuite/`. See [Third-party material](../third-party.md) for every credit in the repository.

## Changing it

- **Runtime option.** Add the field to `Json_Options`, copy it onto `Json_Reader` in `reader_init`, and test `r.<field>` in the code `generate_decoder` emits.
- **Wrapper type** (like `Json_Maybe` or `Variant`). Add an `is_*` helper, cases in `emit_encode`, `emit_decode` and `emit_free`, and the top-level checks in the generators. Variant code is in `variant.jai`.
- **Attribute.** Parse it in `collect_leaves` (`generate.jai`), carry it on `Leaf`, and emit it in both generators. A new owning type needs `emit_free`, or failed decodes leak (`tests/leaks.jai`).
- **Query field kinds** need a `Pair_Kind` and a case in `generate_pair_kinds`.
- **Writer.** A reserved window is valid only until the next append; write at most what you reserved, then `builder_commit`. `tests/encode.jai` pins output text exactly.
- **Vector paths** stay behind `simd_enabled()` and must match scalar results (`tests/differential.jai`). `pow5.jai` and `pow10.jai` are generated; their headers say how.
- **Tree mode.** `Json_Writer` (`tree`, `root`, `frames`) and `Json_Reader` (`tree`, `cur`, `frames`) each have a tree mode in which the usual procedures build or read nodes, so `with=` handlers and variants work unchanged. Variants rewind through `Json_Mark`, which saves the tree position too. `frames` is an `Inline_Stack` holding 16 levels inline; it spills to the heap only for deeper documents, so a shallow encode or typical decode allocates nothing for it.
- **JSONTestSuite fixtures** stay byte-exact. `tools/corpus/gen_json_corpus.py` regenerates `tests/fixtures/suite_cases.jai`.
- **Benchmarks.** `json_benches` emits one procedure per input, type, scan mode and operation; extend that matrix for a new workload. Keep input generation, file reads and pre-decoding before the `for b` loop.
