# Json

`Extensions/Json` provides `to_json`, `from_json` and `free_json`, modelled on serde_json. Encoders and decoders for your types are generated at compile time from `Type_Info`. It builds for wasm. Shared rules are in the [README](README.md#conventions-of-io-tls-http-and-json).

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
free_json(*user);                               // values, Json_Value, Json_Error
```

## Encoding and decoding

- `from_json($T, text, options)` returns `T, Json_Error`. The error has `kind`, `message`, `offset`, `line`, `column` and `path`, where `path` looks like `tags[2]`. `json_path_text(error)` renders it as jsonpath (`$.tags[2]`).
- `write_json(*builder, value)` encodes into a builder.
- Integers are exact over their range, and `.OUT_OF_RANGE` otherwise. 128-bit integers are not supported.
- Floats print as the shortest round-trip string and decode correctly rounded. NaN and infinity encode as `null`.
- Supported types: strings, bools, enums (by name), arrays, pointers, nested and recursive structs, `Hash_Table` with string keys, `Json_Value` and `Variant`.
- Parsing is strict RFC 8259: no BOM, trailing commas, lone surrogates or bad UTF-8.
- A failed decode frees what it allocated and returns a default `T`.
- `free_json` is generated per type (`generate_freer`). It skips fields that still hold their declared default and resets what it frees, so a second call is harmless. Never call it on values that were not decoded.
- `Json_Source { data, fill }` gives a document in pieces. Json gathers it in one buffer before decoding. `Io.read_json` and the HTTP client's `read_json` build one, because Json does not import Io.

`Json_Options` has `max_depth` (256), `max_size` (1 GiB) and the options listed under [Runtime options](#runtime-options).

### Untyped trees

`Json_Value` is the untyped tree.

- Build one with `json_null`, `json_bool`, `json_int` and the like, `json_push` and `json_set`.
- Take members out with `json_remove`. It removes every member of that key and keeps the order.
- Read with `json_get`, `json_at`, `json_count` and `json_as_*`.

`from_json($T, *tree, options)` decodes a parsed `Json_Value` into `T`. The tree can be the whole document or one member from `json_get`. It uses the same notes, options, errors and paths as text, without writing the tree out first. Errors report offset 0, line 1, column 1.

`to_json_value(value)` goes the other way. It returns the tree that parsing `to_json` would give, with invalid UTF-8 becoming U+FFFD as in text. Use it to edit a value or store it with `json_set`.

The tree must outlive a `borrow` result and must not change while decoding.

### Hand-written decoders

A decoder written by hand drives a `Json_Reader` directly:

1. `json_reader_init(*r, text)`
2. The `json_read_*` and `json_begin_*` procedures. `json_read_number` gives a number's checked text.
3. `json_reader_error` on failure, then `json_reader_free`.

[Protobuf](protobuf.md)'s JSON mapping reads this way.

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

Notes go after the member's `;`. Struct-level notes go before `{`. Mistakes are compile errors.

A value may be a quoted JSON string when it holds commas or quotes: `@json(rename="a,b")`. The escapes it reads are `\\`, `\"`, `\n`, `\r`, `\t` and `\uXXXX`.

### Runtime options

`Json_Options` fields:

| Option | Default | Effect |
| --- | --- | --- |
| `deny_unknown_fields` | `false` | every struct denies unknown keys |
| `missing_fields_default` | `false` | a missing field keeps its initializer instead of `.MISSING_FIELD` |
| `duplicate_keys` | `.ERROR` | `.LAST` keeps the last value of a repeated key |
| `borrow` | `false` | strings without escapes (and `Json_Value` keys and numbers) are slices of the input |

`borrow` results point into the input, so the input must outlive them. Do not pass them to `free_json`. Decode into an arena or `temp` (`from_json(T, text, .{ borrow = true },, temp)`) and reset that.

### Missing, null and set

`Json_Maybe(T)` has a `state` of `.MISSING`, `.NULL` or `.SET`, and a `value`. It tells a missing key, a `null` and a value apart. Encoding omits a `.MISSING` member.

## Variants

A [`Variant`](variant.md) is encoded by its live case, tagged with the case's field name (`circle`, or `s64` for the `s64_` case) run through `rename_all`.

- A `void` case (no payload) is `null` when the variant is untagged. Otherwise it is the tag alone: `"none"`, `{"kind":"none"}` or `{"t":"none"}`.
- `null` decodes to the `void` case in every form. A variant without one rejects `null`.
- A variant that is not set holds its first case, so a missing field decodes as that.

| Form | Note | Text for `Circle{ radius = 1 }` |
| --- | --- | --- |
| externally tagged (default) | none | `{"circle":{"radius":1}}` |
| internally tagged | `@json(tag=kind)`, every case a struct | `{"kind":"circle","radius":1}` |
| adjacently tagged | `@json(tag=t,content=c)` | `{"t":"circle","c":{"radius":1}}` |
| untagged | `@json(untagged)`; default when every case is a scalar or enum of a different type (or `void`) | `{"radius":1}` |

- `@json(tags=circle,rect)` names the tags in case order.
- Decoding finds an internal tag anywhere in the object.
- An unknown tag is `.UNKNOWN_VARIANT`, which lists the choices. A missing tag is `.MISSING_FIELD`.
- An untagged variant tries each case in order, and the first that decodes wins. Two cases of one type must therefore be tagged.
- Variants may hold pointers to themselves.
- Bad notes are compile errors.

## Query and form text

`from_query($T, pairs)` and `from_param($T, text)` (`query.jai`) decode URL query and form pairs, and single strings, by the field types. They use the same notes and errors. A repeated key fills an array field. The HTTP server's `Query`, `Form`, `Path` and `Params` use them.

```jai
Search :: struct @json(default) { q: string; limit := 20; tags: [..] string; }
search, error := from_query(Search, pairs);        // "?q=jai&tags=a&tags=b"
page, error2 := from_param(int, "42");
```

## Speed

The generated code is straight-line per struct and field, with no runtime type switch. Keys match by length, then by word compares against constants. Float printing uses Schubfach, and parsing uses Eisel-Lemire.

Vector scans (`Extensions/SIMD`) speed up escaping and string scanning. For texts of at least `json_index_min_size` (256 bytes), a simdjson-style stage 1 index finds string extents. Any anomaly falls back to the scalar reader, so errors are identical on every path.

Other knobs: `json_use_simd` (true), `json_index_min_size` and `json_index_stats`.

Benchmarks: `jacket bench --path stdlib/Extensions/Json`. Fetch real-world inputs first with `PYTHONPATH=tools python3 tools/dev/json_bench_data.py`. `tools/portable/build_portable.py data` also runs it. Each generated or real document, decode or encode operation, and scalar, vector or indexed mode has its own case.

## Comparing with other libraries

`benchmarks/compare/json/benches/json.jai` decodes and encodes the same text and types with Jacket, jaison and Contiguous. Run it with `tools/bench/library_compare.py json` (see [library comparisons](../tools/library-comparisons.md)). It uses three generated documents: a 69 KB API page, 20,000 telemetry records, and a configuration nested 100 deep.

- jaison walks `Type_Info` on every call.
- Contiguous is close on typed decode because it does not unescape strings and checks input only with `assert`.
- `borrow` makes Jacket faster again on typed decodes and untyped trees.

Beyond speed, Jacket's parser follows RFC 8259 with positioned errors, handles surrogate pairs, tells absent from null, and has tagged unions, maps, `flatten`, depth limits and query-string decoding. Neither community library has these.

## Changing it

- **New runtime option.** Add the field to `Json_Options`, copy it onto `Json_Reader` in `reader_init`, and test `r.<field>` in the code `generate_decoder` emits.
- **New wrapper type** (like `Json_Maybe` or `Variant`). Add an `is_*` helper plus cases in `emit_encode`, `emit_decode` and `emit_free`, and the top-level checks in the generators. Variant code is in `variant.jai`.
- **New attribute.** Parse it in `collect_leaves` (`generate.jai`), carry it on `Leaf`, and emit it in the encoder and decoder generators. A new owning type needs `emit_free`, or failed decodes leak (`tests/leaks.jai`).
- **Query field kinds** need a `Pair_Kind` and a case in `generate_pair_kinds`.
- **Writer.** A reserved window is valid only until the next append. Write at most what you reserved, then `builder_commit`. `tests/encode.jai` pins output text exactly.
- **Vector paths** stay behind `simd_enabled()` and must match scalar results (`tests/differential.jai`). `pow5.jai` and `pow10.jai` are generated, and their headers say how.
- **Tree mode.** `Json_Writer` has a tree mode (`tree`, `root`, `frames`) in which the `json_write_*`, `json_begin_*` and `json_key*` procedures build nodes. `Json_Reader` has one (`tree`, `cur`, `frames`) in which `json_peek`, `json_begin_*`, `json_*_next`, `scan_string` and `scan_number` read the nodes. So `with=` handlers and variants work unchanged. Variants rewind through `Json_Mark`, which saves the tree position too. In both, `frames` is an `Inline_Stack` that holds the first 16 levels inline and spills to the heap only for deeper documents. For the writer it points at a stack on `to_json_value`'s own stack, so a text writer stays small. A shallow encode or typical decode allocates nothing for it.
- **JSONTestSuite fixtures** must stay byte-exact. `tools/corpus/gen_json_corpus.py` regenerates `tests/fixtures/suite_cases.jai`.
- **Benchmarks.** `json_benches` emits one selectable procedure for each input, type, scan mode and operation. Extend that matrix when adding a workload. Keep input generation, file reads and pre-decoding before the `for b` loop.
