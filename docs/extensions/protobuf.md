# Protobuf

`Extensions/Protobuf` reads and writes Protocol Buffers in the binary wire format, the proto3 JSON mapping and the text format, with types, encoders and decoders generated at compile time from a `.proto` schema, without `protoc` or a build file. It supports proto3, proto2 and editions 2023 and 2024, passes Google's binary and JSON conformance suites and answers its text format tests.

```jai
#import "Basic";
Proto :: #import "Extensions/Protobuf";
Api   :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
message Address { string city = 1; }
message Person {
    uint64 id = 1;
    string name = 2;
    repeated string tags = 3;
    Address address = 4;
}
END);

main :: () {
    person := Api.Person.{ id = 7, name = "Ada" };

    bytes, failed := Proto.encode(person);
    defer free(bytes.data);
    back, error := Proto.decode(Api.Person, bytes);
    defer Proto.free_protobuf(*back);
    print("% % % % %\n", failed.kind, bytes.count, error.kind, back.id, back.name);

    json, _ := Proto.to_json(back);
    print("%\n", json);

    parsed, problem := Proto.from_text(Api.Person, "name: 'Ada' tags: ['a', 'b'] address { city: \"London\" }");
    defer Proto.free_protobuf(*parsed);
    print("% %\n", problem.kind, parsed.address.city);
    print("%", Proto.to_text(parsed));

    _, short := Proto.decode(Api.Person, .[cast(u8) 0x12, 5, 65]);
    print("%\n", Proto.error_text(short));
}
```

```text
NONE 7 NONE 7 Ada
{"id":"7","name":"Ada"}
NONE London
name: "Ada"
tags: "a"
tags: "b"
address {
  city: "London"
}
TRUNCATED at name (offset 2)
```

Import the runtime with a name (`Proto ::`), since a plain `#import` would put `encode` and `Protobuf_Error` in your scope.

## Schemas

`Extensions/Protobuf/Schema` takes exactly one of `PATH`, a `.proto` file absolute or relative to the compiler's working directory (`Proto.beside("x.proto")` makes it relative to the calling file), `DIR`, every `.proto` under a folder in one module, or `TEXT`, the schema itself:

```jai fragment
Api :: #import "Extensions/Protobuf/Schema"(DIR = #run Proto.beside("proto"));
using Api.acme.billing;            // Invoice, Invoice.Line, Currency ...
```

| Parameter | Default | Effect |
| --- | --- | --- |
| `MAP` | `.HASH_MAP` | map type: `.HASH_MAP` (`Extensions/Hash_Map`), `.TABLE` (`Hash_Table`), `.ARRAY` (`[..] Proto.Protobuf_Map_Entry(K, V)`, wire order, duplicates kept), `.CUSTOM` |
| `MAP_MODULE`, `MAP_TYPE`, `MAP_INSERT`, `MAP_DEINIT` | | with `.CUSTOM`: a module whose polymorphic `TYPE(K, V)` has an insert `(*map, key, value)`, a deinit, and a `for_expansion` that gives the key as `it_index` |
| `IMPORT_PATHS` | | extra folders to search for imports |
| `STRIP_ENUM_PREFIX` | `false` | `Status.STATUS_ACTIVE` becomes `Status.ACTIVE`, unless another value already has the short name |

Imports are looked up next to the importing file, then in the `;`-separated `IMPORT_PATHS`. `import public` re-exports, a plain import's own imports stay private and a cycle is an error at the `import` line. The `google/protobuf/*.proto` files (`timestamp`, `duration`, `any`, `empty`, `wrappers`, `struct`, `field_mask`, `source_context`, `type`, `api`, `descriptor`) are built in and need no files, though one on disk with the same path wins; they're plain messages without helpers, and `Any` becomes `Any_`. The built-in `descriptor.proto` has only the `*Options` messages, enough to declare custom options such as `google.api.http`, so put the real file on `IMPORT_PATHS` to use the descriptor types.

Each import of the Schema module is its own set of types, so a `.proto` two imports both pull in gives two copies, as do different parameters. To share types, use one `DIR` import or one `PATH` importing the rest. `package a.b;` nests the types in namespaces (`Api.a.b.Person`), a part that is a Jai keyword gets a trailing `_` (`google.type.Date` is `Api.google.type_.Date`), nested messages and enums are constants in their parent and schema errors point at the `.proto` file, line and column. `Schema.protobuf_generate(text, options)` returns the generated Jai for checking in or your own `#insert`, and `jaic stdlib/Extensions/Protobuf/tools/gen.jai -interp -- schema.proto` prints it.

## Types

| proto | Jai |
| --- | --- |
| `int32` `sint32` `sfixed32` / `int64` `sint64` `sfixed64` | `s32` / `s64` |
| `uint32` `fixed32` / `uint64` `fixed64` | `u32` / `u64` |
| `float` `double` `bool` | `float32` `float64` `bool` |
| `string` / `bytes` | `string` (UTF-8 checked on decode) / `[] u8` |
| enum | `enum s32`; an open enum keeps an unknown number as the value, a closed enum (proto2, `enum_type = CLOSED`) puts it in the unknown fields |
| message field | `*T`; null means absent |
| `optional` scalar (proto3), explicit presence (proto2, editions) | `Proto.Protobuf_Optional(T)`: `has`, `value`; `[default = x]` sets `value` while `has` stays false |
| `required` / `LEGACY_REQUIRED` | `Proto.Protobuf_Optional(T)` for scalars, `*T` for messages; checked by `encode` and by every reader: `decode`, `from_json`, `from_text` and the `merge` forms (`.MISSING_REQUIRED` with the path) |
| proto2 `group` | a nested message, delimited on the wire |
| `repeated T` | `[..] T`; packed by default in proto3 and editions, expanded in proto2, both forms decoded |
| `map<K, V>` | set by `MAP` |
| `oneof` | `Variant(struct { none: void; ... })` with `which == .NONE` when unset |

Field names that are keywords get a trailing `_` (`type_`), and `json_name` becomes `@Json(rename="...")` so [Json](json.md) uses it too. Every message keeps unknown fields and writes them back, `Proto.unknown_fields(*message)` giving their wire bytes, and it holds them and its decode storage through one pointer (`proto_extra`), so a message with neither pays 8 bytes. To set a oneof, `c.via.which = .EMAIL; c.via.email = "ada@example.com";`, freeing the old member first if it owns memory.

`syntax = "proto3"`, `"proto2"` and `edition = "2023"` or `"2024"` resolve to one set of features per field. These are `field_presence` (`EXPLICIT`, `IMPLICIT`, `LEGACY_REQUIRED`), `enum_type` (`OPEN`, `CLOSED`), `repeated_field_encoding` (`PACKED`, `EXPANDED`), `utf8_validation` (`VERIFY`, `NONE`; strings are checked in proto3 and editions but not proto2), `message_encoding` (`LENGTH_PREFIXED` or the group encoding `DELIMITED`) and `json_format`, which is read and ignored. proto2 and proto3 have fixed defaults, and editions override them with `option features.x = ...` on a file, message, field, oneof or enum, for everything inside.

## Runtime

| Proc | Does |
| --- | --- |
| `encode(value)` | bytes and `Protobuf_Error`: one exact-size allocation, or `.TOO_LARGE` past 2 GiB - 1 |
| `encode_into(*[..] u8, value)` | appends; on error the destination is unchanged |
| `size(value)` | encoded size in bytes |
| `decode(T, bytes, options)` | value plus `Protobuf_Error`; a failed decode frees what it made and returns zero |
| `merge(*value, bytes, options)` | protobuf merge: scalars replace, repeated append, messages merge, map keys replace |
| `free_protobuf(*value)` | releases a decoded message; safe to call twice. A `Protobuf_Error` owns nothing: `path` and `message` live in temporary storage |
| `error_text(error)` | the error on one line |
| `equal(a, b)` | deep, including unknown fields |
| `to_json(value, options)` | proto3 JSON text and `Protobuf_Error` |
| `write_json(*String_Builder, value, options)` | appends the JSON |
| `from_json(T, text, options)`, `merge_json(*value, text, options)` | read proto3 JSON; a failed read frees what it made |

`Decode_Options` sets `max_depth` (100), `max_size` (2 GiB - 1), `discard_unknown`, `borrow`, where strings and bytes point into the input, which must outlive the value and which `free_protobuf` leaves alone, and `skip_utf8`, which is faster on text-heavy messages but lets a string hold any bytes, so keep the check for input you don't trust. A `Protobuf_Error` has a `kind` (`.TRUNCATED`, `.BAD_TAG`, `.BAD_WIRE_TYPE`, `.BAD_GROUP`, `.VARINT_TOO_LONG`, `.TOO_DEEP`, `.TOO_LARGE`, `.BAD_UTF8`, `.FIELD_ZERO`, `.MISSING_REQUIRED`, and for JSON `.BAD_JSON`, `.BAD_VALUE`, `.UNKNOWN_FIELD`, `.DUPLICATE_FIELD`, `.UNKNOWN_TYPE`), an `offset`, a `path` such as `address.lines[2]` and a JSON `message`. It owns nothing: its strings are in temporary storage until the next reset.

A copying decode makes a handful of allocations rather than one per field, strings and bytes going into chunks that grow with the input (never more than the bytes left) and repeated fields and nested messages into an arena the top-level message owns, so decoding 2,000 tracing spans takes 18 allocations and a `borrow` decode 14. Free only the top-level value: nested messages, repeated fields and decoded strings are views into its blocks, so don't free them or move them into another message. A message decoded on its own may be moved whole into a field of another one, which then frees it, and `merge`, `merge_json` and `merge_text` can add to it there. `merge` and decoding into an existing value add blocks, earlier values staying valid until `free_protobuf`. Assigning a field your own allocation from the same allocator is fine, but to take a string or bytes from another decoded message copy it with `Proto.set_string(*owner, *owner.field, value)` or `set_bytes`, and a replaced value in a block is never freed early. A message built by hand frees field by field.

## Extensions

Each `extend` field becomes a constant in its package or declaring message, and its value lives in the extended message's unknown fields, so decode, encode, merge and equality carry it:

```jai fragment
Proto.set(*base, Api.ext.label, "hi");
label, found := Proto.get(*base, Api.ext.label);
Proto.add(*base, Api.ext.nums, 3);
nums := Proto.get(*base, Api.ext.nums);   // [..] s32
defer Proto.free_protobuf(*nums);
```

`get` returns the value and whether it was there, the `[default = ...]` when absent, every element of a repeated one (packed or not), the last of a scalar and merged message occurrences. `set`, `add` and `clear` rewrite the unknown bytes and `has` tests for a value. Strings and bytes from `get` point into the message until it changes or is freed, message values are freed with `free_protobuf`, strings are UTF-8 checked on decode, numbers are checked against the `extensions` ranges and duplicates rejected across imports, `discard_unknown` drops them and `message_set_wire_format` isn't supported. In JSON they're `"[pkg.extension]"` keys after the regular fields, only those declared in the extendee's own schema module being known.

## JSON

`to_json` follows the proto3 JSON mapping: lowerCamelCase keys or `json_name`, 64-bit integers as strings, enums by name, bytes as base64, fields in declaration order and implicit-presence ones only when not default. `from_json` also takes the `.proto` names, numbers for enums and quoted or plain numbers. Timestamp is RFC 3339, Duration `"1.500s"`, FieldMask one string, the wrappers bare values and Struct, Value and ListValue plain JSON. An Any prints `@type` and the message's fields, so the reader needs to know the types: pass `registry = Api.proto_registry`, which each schema module generates listing every message. `Json_Options` has `emit_defaults`, `proto_names`, `enum_numbers`, `pretty` (two spaces), `ignore_unknown_fields` (unknown keys and enum names), `max_depth` (100) and `registry`. `to_json` fails with `.TOO_DEEP` for an Any nested past `max_depth`. A message can contain itself through its pointers: `encode` and `to_json` fail with `.TOO_DEEP`, `size` returns 2 GiB and `to_text` leaves out the field that leads back, and logs it. JSON costs nothing until a program calls it, a message's codec being built from its type on first use and a schema module adding only notes and the registry.

## Text format

`to_text` writes one field per line, two spaces deeper per level, in declaration order, and `from_text` reads it. Enums print by name and read by name or number. Strings and bytes take C, `\x`, octal, `\u` and `\U` escapes and adjacent literals join. Messages use `{}` or `<>` with an optional `:`, and fields may be separated by `,` or `;`. Repeated ones may be a `[1, 2]` list, and `#` starts a comment. A map is a repeated `key`/`value` message in unspecified order. `Any` prints as `[type.googleapis.com/pkg.Type] { ... }` when its type is in `Text_Options.registry` (a module's `proto_text_registry`, or several joined), extensions as `[pkg.name]` and group fields under the message's name. Unknown fields are errors, except reserved names or with `ignore_unknown_fields`, and `print_unknown_fields` writes kept ones by number, though they can't be read back that way. `Text_Options` also has `single_line` and `max_depth`, past which an Any prints as its `type_url` and `value` fields, and errors are `.BAD_TEXT`, `.BAD_VALUE`, `.UNKNOWN_FIELD`, `.DUPLICATE_FIELD`, `.UNKNOWN_TYPE` and `.MISSING_REQUIRED` with the field's path.

## gRPC services

By default only messages are generated, without importing Http or Tls. `GRPC = true` on a Schema import, `Generate_Options.grpc = true` with `protobuf_generate` or `--grpc` to `gen.jai` also emits [gRPC services](grpc.md), parsing service and method options, resolving endpoints to visible messages, covering all four streaming cardinalities, keeping original names on the wire and reporting name collisions at schema locations. Each service gets typed client and server contexts, method descriptors, unary call conveniences and `Handlers` with `register`; handlers and their state belong to you and must outlive every registered request. The adapters use the same message types and the common Grpc runtime, and the transport is native only.

## Not supported

Editions newer than 2024, unknown features being a schema error and custom feature extensions such as `pb.cpp` ignored; `service` blocks without `GRPC`; reflection; and reading unknown fields by number from text.

## Other libraries and speed

| | Protobuf | [jai-protobuf](https://github.com/segcore/jai-protobuf) |
| --- | --- | --- |
| Code generation | at compile time from the `.proto` | at compile time from the `.proto` |
| Strings | copied, or borrowed with `borrow` | always point into the input |
| UTF-8 and required fields | checked (`skip_utf8` turns UTF-8 off) | not checked |
| Unknown fields | kept and written back | dropped |
| Malformed input | rejects field 0 and stray end-group tags; depth limit | accepts them; no depth limit |
| Recursive messages | yes | not supported |
| proto3 JSON, text format, extensions, equality | yes | no |
| Well-known types | built in | need the files |
| Editions | 2023 and 2024 | proto3 behaviour only |
| Reflection | no | no |

<!-- bench-results:protobuf -->
| Workload | jacket | borrow | unchecked | jai_protobuf |
| --- | --- | --- | --- | --- |
| encode_mixed | 94.1 ns | n/a | n/a | 242 ns 2.57x |
| decode_mixed | 160 ns | 136 ns 0.85x | 136 ns 0.85x | 137 ns 0.86x |
| encode_packed | 13.1 us | n/a | n/a | 13.2 us 1.01x |
| decode_packed | 13 us | 13.1 us 1.01x | n/a | 13 us 1.00x |
| encode_deep | 1.45 us | n/a | n/a | n/a |
| decode_deep | 1.45 us | 1.43 us 0.99x | 1.42 us 0.98x | n/a |
| encode_logs | 22.4 us | n/a | n/a | 66.3 us 2.96x |
| decode_logs | 38.9 us | 26.4 us 0.68x | 21.9 us 0.56x | 40 us 1.03x |
| encode_spans | 359 us | n/a | n/a | 1.09 ms 3.04x |
| decode_spans | 733 us | 582 us 0.79x | 467 us 0.64x | 570 us 0.78x |

| Allocations per call | jacket | borrow | unchecked | jai_protobuf |
| --- | --- | --- | --- | --- |
| decode_deep | 4 (3,644 B) | 4 (3,640 B) | 4 (3,640 B) | n/a |
| decode_logs | 6 (197,732 B) | 4 (105,120 B) | 4 (105,120 B) | 8 (130,560 B) |
| decode_mixed | 2 (917 B) | 2 (840 B) | 2 (840 B) | 1 (192 B) |
| decode_packed | 1 (1,048,576 B) | 1 (1,048,576 B) | n/a | 1 (1,048,576 B) |
| decode_spans | 12 (1,847,407 B) | 8 (1,384,512 B) | 8 (1,384,512 B) | 5,346 (2,685,952 B) |
| encode_deep | 2 (649 B) | n/a | n/a | n/a |
| encode_logs | 5 (105,680 B) | n/a | n/a | 1 (98,000 B) |
| encode_mixed | 1 (83 B) | n/a | n/a | 1 (83 B) |
| encode_packed | 1 (1,048,580 B) | n/a | n/a | 1 (1,048,580 B) |
| encode_spans | 10 (835,995 B) | n/a | n/a | 1 (574,363 B) |

Time per iteration; the ratio is to jacket, lower is faster. Apple M5, 16 GB, macOS 27.2; 2026-12-02; jacket f93816aee; `library_compare.py protobuf --libraries jacket,borrow,unchecked,jai_protobuf`.
<!-- /bench-results:protobuf -->

`benchmarks/compare/protobuf` runs one schema and the same values through both libraries after checking that each decodes the other's bytes: a mixed message, 1 MiB of packed `fixed32`, 64 levels of nesting (not in jai-protobuf), 1,000 log lines and 2,000 tracing spans. `borrow` points strings into the input as jai-protobuf does, and `unchecked` adds skipping the UTF-8 check, the closest match to it. Jacket encodes faster except for packed arrays, where the two are level. Decoding like for like it's level on small messages and faster on logs and spans, while the default decode, which copies and checks every string, is behind jai-protobuf on the mixed message and the spans. `benchmarks/compare/protobuf/cpp/build.py` runs the same shapes through Google's C++ library.

`tools/conformance/protobuf/run.py` runs Google's `conformance_test_runner` (protobuf 37.0) on Linux. It downloads the release with the abseil and jsoncpp it needs (SHA-256 checked), builds the runner with CMake and runs it inside the `tools/bench` sandbox (`bwrap`), with no network, home directory or repository. `testee.jai` is what the runner drives over stdin and stdout, generating messages from the release's own `.proto` files, with `--maximum_edition 2024 --enforce_recommended`. Every binary and JSON test passes (5,786) and `failure_list.txt` is empty; the text format tests are answered too, the 4 on the unstable edition and the JSPB format being reported as skipped. The `protobuf conformance` workflow runs nightly.

```sh
python3 tools/conformance/protobuf/run.py
```

`jacket bench --path stdlib/Extensions/Protobuf` has a case per shape and mode (add `--interp generation` for schema generation in the interpreter), and a nightly job in `.github/workflows/fuzz.yml` fuzzes the binary and JSON decoders under ASan (`fuzz/stdlib/properties/Protobuf.jai`). `tools/protobuf_schemas` checks real schemas (ONNX, OpenTelemetry, Pub/Sub, TensorFlow, Kubernetes, googleapis, Envoy and others in `schemas.json`), fetched by pinned hash: each is generated in the interpreter, built at `-O2` to round-trip a message, and its generation time, build time and emitted size reported.

```sh
python3 -I tools/protobuf_schemas/fetch.py
python3 -I tools/protobuf_schemas/measure.py --jaic target/release/jaic --json out.json
```

Schemas are cached in `target/protobuf-schemas` and scratch output goes to `target/protobuf-schemas-out` (`--cache`, `--out`, `$PROTOBUF_SCHEMAS_CACHE`). `--protoc` and `--jai-protobuf` add sandboxed protoc and jai-protobuf rows, with `--protoc-path` or `$PROTOC` and `--protobuf-src` or `$PROTOBUF_SRC`, and `--cxx-include DIR` adds C++ headers.
