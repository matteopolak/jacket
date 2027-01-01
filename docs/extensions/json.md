# Json

`Extensions/Json` turns your types into JSON and back. The code that does it is generated for each type at compile time, so there's nothing to register and a type the module can't handle is a compile error. The model, down to the attribute names, is serde_json.

```jai
#import "Basic";
#import "Extensions/Json";

User :: struct @Json(rename_all="camelCase") {
    id: int;
    display_name: string;
    email: string; @Json(default, skip_serializing_if="empty")
    tags: [..] string;
}

main :: () {
    user, error := from_json(User, "{\"id\": 7, \"displayName\": \"Ada\", \"tags\": [\"admin\"]}");
    defer free_json(*user);

    print("% % %\n", error.kind, user.display_name, user.tags);
    print("%\n", to_json(user));
}
```

```text
NONE Ada ["admin"]
{"id":7,"displayName":"Ada","tags":["admin"]}
```

`to_json(value, pretty = true)` indents, and `write_json(*builder, value)` appends to a `String_Builder` you already have. The types that work are strings, `bool`, integers up to 64 bits, floats, enums (by name), arrays, pointers, nested and recursive structs, `Hash_Table` with string keys, [`Variant`](variant.md) and `Json_Value`. Integers are exact over their range, floats print as the shortest text that reads back as the same number, and NaN and infinity are written as `null`.

## Errors

`from_json` returns the value and a `Json_Error`, whose `kind` is `.NONE` on success. A failure leaves the value at its default, after freeing whatever had been allocated, and the error says where the trouble is in both senses, as a position in the text and as a path into the document:

```jai
#import "Basic";
#import "Extensions/Json";

Server :: struct @Json(deny_unknown_fields) {
    host: string;
    port: u16;
}

main :: () {
    text := "[{\"host\": \"a.example\", \"port\": 80},\n {\"host\": \"b.example\", \"port\": 80000}]";
    _, error := from_json([] Server, text);
    print("%\n%\n", error_text(error), json_path_text(error));

    _, extra := from_json(Server, "{\"host\": \"x\", \"port\": 1, \"tls\": true}");
    print("%\n", error_text(extra));
}
```

```text
number `80000` is out of range for uint16 at line 2, column 32 ([1].port)
$[1].port
unknown field `tls` at line 1, column 26
```

The error has `message`, `offset`, `line`, `column` and `path`, and it owns nothing: the text in it lives in temporary storage, so there's nothing to free. Parsing is strict RFC 8259, which means no byte order mark, no trailing commas, no lone surrogates and no bad UTF-8. A field the struct declares but the document doesn't have is `.MISSING_FIELD`, a key repeated in an object is `.DUPLICATE_FIELD`, and keys the struct doesn't have are skipped unless you ask otherwise.

## Notes

`@Json(...)` after a member's `;`, or before a struct's `{`, changes how it's coded. It is one [`Reflect`](reflect.md#the-note-format) note: flags, `name="value"` and `name(values)`, as in `@Json(rename="userId", alias("uid"), default)`. A note that makes no sense is a compile error.

| Note | On | Effect |
| --- | --- | --- |
| `rename="x"`, `alias("y")` | member | the key's name; extra keys that are accepted |
| `rename_all="RULE"` | struct | a case rule such as `camelCase`, `snake_case` or `kebab-case` |
| `default` | member, struct | a missing field keeps its initializer |
| `skip`, `skip_serializing`, `skip_deserializing` | member | leave it out in both or one direction |
| `skip_serializing_if="empty"` (or `"zero"`, `"null"`) | member | leave it out when it is |
| `flatten` | member | a struct member's fields become the outer object's |
| `with="name"` | member | code it with `T.name_encode(w, *field)` and `T.name_decode(r, *field)`, declared in the struct |
| `as_number` | enum member | write the enum as a number |
| `deny_unknown_fields` | struct | unknown keys are errors |
| `transparent` | struct | a struct with one field is coded as that field |

`Json_Options`, the last argument of `from_json`, changes the same things for a whole document:

| Field | Default | Effect |
| --- | --- | --- |
| `deny_unknown_fields` | `false` | every struct denies unknown keys |
| `missing_fields_default` | `false` | a missing field keeps its initializer |
| `duplicate_keys` | `.ERROR` | `.LAST` keeps the last value of a repeated key |
| `borrow` | `false` | strings without escapes point into the input |
| `max_depth` | 256 | how deeply values may nest |
| `max_size` | 1 GiB | how long the input may be |
| `scan` | `.AUTO` | which scanning code runs; the result is the same |

## Memory

`free_json(*value)` releases what decoding allocated, through a procedure generated for the type. It skips fields still holding their declared default and resets what it frees, so calling it twice does no harm, but it's only for values that came out of decoding.

With `borrow`, strings that needed no unescaping, and the keys and numbers of a `Json_Value`, are slices of your input, which must then outlive the result. Don't pass such a result to `free_json`. Decode into temporary storage or an arena and drop that instead:

```jai
#import "Basic";
#import "Extensions/Json";

main :: () {
    text := "{\"name\": \"Ada\"}";
    Named :: struct { name: string; }
    named, _ := from_json(Named, text, .{ borrow = true },, temp);
    print("%\n", named.name);
    reset_temporary_storage();
}
```

## When the shape isn't known

Decoding into `Json_Value` gives a tree. Read it with `get`, `at`, `count` and the `as_*` procedures, which report whether the value had that kind, and change it with `set`, `push` and `erase` (which removes every member with a key and keeps the order of the rest). `json_int`, `json_bool`, `json_null` and their siblings build new values, and `to_json_value(value)` makes the tree that parsing `to_json(value)` would, with invalid UTF-8 replaced by U+FFFD.

A tree can also be decoded into a type, the whole of it or one member, with the same notes, options and paths as text, though positions are all reported as line 1, column 1:

```jai
#import "Basic";
#import "Extensions/Json";

Limits :: struct {
    rate: int;
    burst: int;
}

main :: () {
    tree, _ := from_json(Json_Value, "{\"version\": 2, \"limits\": {\"rate\": 10, \"burst\": 20}}");
    defer free_json(*tree);

    version, ok := as_s64(get(*tree, "version"));
    print("% %\n", version, ok);

    limits, _ := from_json(Limits, get(*tree, "limits"));
    print("% %\n", limits.rate, limits.burst);

    set(*tree, "version", json_int(3));
    print("%\n", to_json(tree));
}
```

```text
2 true
10 20
{"version":3,"limits":{"rate":10,"burst":20}}
```

The tree has to outlive a `borrow` result and mustn't change while being decoded.

## Missing, null and set

A patch request needs to tell a key that isn't there from a `null`. A field of type `Json_Field(T)` has a `value` and a `state` of `.MISSING`, `.NULL` or `.SET`, and encoding omits a missing one:

```jai
#import "Basic";
#import "Extensions/Json";

Patch :: struct {
    name: Json_Field(string);
    age: Json_Field(int);
}

main :: () {
    patch, _ := from_json(Patch, "{\"name\": null}");
    print("% %\n", patch.name.state, patch.age.state);
    print("%\n", to_json(patch));
}
```

```text
NULL MISSING
{"name":null}
```

## Variants

A [`Variant`](variant.md) is written as its live case, tagged with the case's name (for a case type `Circle`, `circle`; for `s64_`, `s64`), run through `rename_all`. The tag can sit in four places:

| Form | Note | A `Circle` with radius 1 |
| --- | --- | --- |
| externally tagged (default) | none | `{"circle":{"radius":1.0}}` |
| internally tagged | `@Json(tag="kind")`, all cases structs | `{"kind":"circle","radius":1.0}` |
| adjacently tagged | `@Json(tag="t", content="c")` | `{"t":"circle","c":{"radius":1.0}}` |
| untagged | `@Json(untagged)`, or by default when every case is a scalar or enum of a different type, or `void` | `{"radius":1.0}` |

`@Json(tags("circle", "rect"))` names the tags in case order, and an internal tag may appear anywhere in the object. A `void` case is `null` when untagged and otherwise the bare tag (`"none"`, `{"kind":"none"}` or `{"t":"none"}`), and `null` decodes to the `void` case in every form, while a variant without one rejects it. An unset variant holds its first case, so a missing field decodes as that. An unknown tag is `.UNKNOWN_VARIANT`, with the choices in the message, and a missing tag is `.MISSING_FIELD`. An untagged variant tries its cases in order and the first that decodes wins, so two cases of one type must be tagged. Variants may hold pointers to themselves.

## Query strings and forms

The same notes and errors apply to URL query and form text. `from_query($T, pairs)` fills a struct from name and value pairs, a repeated name filling an array, and `from_param($T, text)` decodes one string. The HTTP server's `Query`, `Form`, `Path` and `Params` are built on them.

```jai
#import "Basic";
#import "Extensions/Json";

Search :: struct @Json(default) {
    q: string;
    limit := 20;
    tags: [..] string;
}

main :: () {
    pairs := Query_Pair.[.{ "q", "jai" }, .{ "tags", "a" }, .{ "tags", "b" }];
    search, _ := from_query(Search, pairs);
    page, _ := from_param(int, "42");
    print("% % % %\n", search.q, search.limit, search.tags, page);
}
```

```text
jai 20 ["a", "b"] 42
```

## Streams and hand-written decoders

A `Json_Source { data, fill }` hands over a document in pieces, which are gathered into one buffer before decoding starts. Json doesn't import `Io`, so `Io.read_json` and the HTTP client's `read_json` build one for you. A decoder you write yourself drives a `Json_Reader`: `json_reader_init(*r, text)`, then the `json_begin_*` and `json_read_*` procedures (`json_read_number` gives a number's checked text), `json_reader_error` after a failure and `json_reader_free` at the end. [Protobuf](protobuf.md)'s JSON mapping reads this way.

The conventions shared with the other network modules are in the [README](README.md#conventions-of-io-tls-http-and-json). The module builds for wasm too.

## Speed

Generated code is straight-line for each struct and field, with no switch on types at run time. Keys are matched by length and then by comparing words with constants, floats are printed with Schubfach and parsed with Eisel-Lemire, and vector scans (`Extensions/SIMD`) speed up escaping and string scanning. Texts of 256 bytes or more get a simdjson-style first pass that indexes where the strings are, and anything unusual falls back to the scalar reader, so errors are identical on every path. `Json_Options.scan` can force `.SCALAR`, `.VECTOR` or `.INDEXED` for comparisons, and `index_stats()` counts how the index did.

## Compared with other libraries

| | Json | jaison | Contiguous |
| --- | --- | --- | --- |
| Codecs | generated per type at compile time | walks `Type_Info` on every call | generated per type at compile time |
| Input checking | strict RFC 8259, errors returned | not strict RFC 8259 | mostly `assert`, some failures returned as `false` |
| String escapes | decoded | decoded | not decoded |
| Errors with offset, line, column and path | yes | no | no |
| Surrogate pairs | yes | no | no |
| Absent told apart from `null` | yes (`Json_Field`) | no | no |
| Tagged unions | yes ([Variant](variant.md)) | no | no |
| Typed maps | yes | no | no |
| `flatten` | yes | `using` members | no |
| Depth and size limits | yes | no | no |
| Query-string decoding | yes | no | no |

`benchmarks/compare/json` decodes and encodes the same text and types with each: a 69 KB API page, 20,000 telemetry records and a configuration nested 100 deep, `borrow` being Json with `borrow = true`.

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

`jacket bench --path stdlib/Extensions/Json` has a case per document, operation and scan mode. Fetch its real-world inputs first with `python3 tools/dev/json_bench_data.py` (`tools/portable/build_portable.py data` runs it too).

## Credits

The attribute names and encoding rules are modelled on [serde](https://serde.rs) and [serde_json](https://github.com/serde-rs/json) (MIT OR Apache-2.0). Number parsing is the Eisel-Lemire algorithm and shortest printing is Schubfach, with tables built by the recipes the papers and the fast_float project describe. `tests/suite.jai` runs the cases of [JSONTestSuite](https://github.com/nst/JSONTestSuite) (MIT), fetched by `tools/conformance/json/fetch.py` into `target/json-conformance/`. See [Third-party material](../third-party.md) for every credit in the repository.
