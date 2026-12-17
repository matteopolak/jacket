# Protobuf

`Extensions/Protobuf` reads and writes Protocol Buffers in the binary wire format and the proto3 JSON mapping. Types, encoders and decoders are generated at compile time from a `.proto` schema, with no `protoc` and no build file. It supports proto3, proto2 and editions 2023 and 2024, and passes Google's binary and JSON conformance suites.

## Compared with other libraries

| | Protobuf | [jai-protobuf](https://github.com/segcore/jai-protobuf) |
| --- | --- | --- |
| Code generation | at compile time from the `.proto` | at compile time from the `.proto` |
| Strings | copied, or borrowed with `borrow` | always point into the input |
| UTF-8 and required fields | checked (`skip_utf8` turns UTF-8 off) | not checked |
| Unknown fields | kept and written back | dropped |
| Malformed input | rejects field 0 and stray end-group tags; depth limit | accepts them; no depth limit |
| Recursive messages | yes | do not compile |
| proto3 JSON, extensions, equality | yes | no |
| Well-known types | built in | need the files |
| Editions | 2023 and 2024 | proto3 behaviour only |
| Text format, reflection | no | no |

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

`benchmarks/compare/protobuf` runs the same schema and values through both libraries, after checking that each decodes the other's bytes: a mixed message, 1 MiB of packed `fixed32`, 64 levels of nesting (not in jai-protobuf), 1,000 log lines and 2,000 tracing spans. `borrow` points strings into the input as jai-protobuf does, and `unchecked` is `borrow` without the UTF-8 check, the closest match to jai-protobuf. Jacket encodes 2.5 to 3 times faster; decoding like for like (`unchecked`), it is as fast on small messages and faster on logs and spans. The default decode copies and checks every string, which costs 15 to 20% on string-heavy messages. `benchmarks/compare/protobuf/cpp/build.py` runs the same shapes through Google's C++ library. See [library comparisons](../tools/library-comparisons.md).

## Encoding and decoding a message

```jai
Proto :: #import "Extensions/Protobuf";
Api   :: #import "Extensions/Protobuf/Schema"(PATH = #run Proto.beside("proto/person.proto"));

Inline :: #import "Extensions/Protobuf/Schema"(TEXT = #string END
syntax = "proto3";
message Ping { uint64 id = 1; string note = 2; }
END);

main :: () {
    p := Inline.Ping.{ id = 7, note = "hi" };
    bytes := Proto.encode(p);                          // [] u8 from context.allocator
    q, error := Proto.decode(Inline.Ping, bytes);      // error.kind == .NONE on success
    Proto.free_protobuf(*q);
}
```

Import the runtime with a name (`Proto ::`). A plain `#import` puts `encode` and `Error` in your scope. Release a decoded message with `Proto.free_protobuf(*message)`.

## Schemas

`Extensions/Protobuf/Schema` takes exactly one of:

- `PATH`: a `.proto` file, absolute or relative to the compiler's working directory. `Proto.beside("x.proto")` makes it relative to the calling file.
- `DIR`: every `.proto` under a folder, into one module.
- `TEXT`: the schema itself.

```jai
Api :: #import "Extensions/Protobuf/Schema"(DIR = #run Proto.beside("proto"));
using Api.acme.billing;            // Invoice, Invoice.Line, Currency ...
```

Other parameters:

| Parameter | Default | Effect |
| --- | --- | --- |
| `MAP` | `.HASH_MAP` | map type: `.HASH_MAP` (`Extensions/Hash_Map`), `.TABLE` (`Hash_Table`), `.ARRAY` (`[..] Proto.Protobuf_Map_Entry(K, V)`, wire order, duplicates kept), `.CUSTOM` |
| `MAP_MODULE`, `MAP_TYPE`, `MAP_INSERT`, `MAP_DEINIT` | | with `.CUSTOM`: a module whose polymorphic `TYPE(K, V)` has an insert `(*map, key, value)`, a deinit, and a `for_expansion` that gives the key as `it_index` |
| `IMPORT_PATHS` | | extra folders to search for imports |
| `STRIP_ENUM_PREFIX` | `false` | `Status.STATUS_ACTIVE` becomes `Status.ACTIVE`, unless another value already has the short name |

### Imports

- Imports are looked up next to the importing file, then in `IMPORT_PATHS` (`;`-separated folders).
- `import public` re-exports. A plain import's own imports stay private.
- A cycle is an error at the `import` line.
- `google/protobuf/*.proto` (`timestamp`, `duration`, `any`, `empty`, `wrappers`, `struct`, `field_mask`, `source_context`, `type`, `api`, `descriptor`) are built in, so they need no files. A file with the same import path on disk wins. These are plain messages with no helper procs. `Any` becomes `Any_`.
- The built-in `descriptor.proto` holds only the `*Options` messages. That is enough to declare custom options (`google.api.http`, `validate.rules`). To use the descriptor types themselves, put the real file on `IMPORT_PATHS`.

Each import of the Schema module is its own set of types. A `.proto` that two imports both pull in gives two distinct copies of its types. When types must be shared, use one `DIR` import, or one `PATH` that imports the rest. Different parameters also give different module instances, so their types are distinct.

### Names

`package a.b;` puts the types in nested namespaces: `Api.a.b.Person`. A package part that is a Jai keyword gets a trailing `_`: `google.type.Date` is `Api.google.type_.Date`. Nested messages and enums are constants inside their parent: `Person.Address`.

Schema errors point at the `.proto` file, line and column.

`Schema.protobuf_generate(text, options)` returns the generated Jai as a string, for checked-in code or your own `#insert`. `jaic stdlib/Extensions/Protobuf/tools/gen.jai -interp -- schema.proto` prints it.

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
| `required` / `LEGACY_REQUIRED` | `Proto.Protobuf_Optional(T)` for scalars, `*T` for messages; checked on decode and encode (`.MISSING_REQUIRED` with the path) |
| proto2 `group` | a nested message, delimited on the wire |
| `repeated T` | `[..] T`; packed by default in proto3 and editions, expanded in proto2, both forms decoded |
| `map<K, V>` | set by `MAP` |
| `oneof` | `Variant(struct { none: void; ... })` with `which == .NONE` when unset |

- Field names that are Jai keywords get a trailing `_` (`type_`).
- `json_name` becomes `@json(rename=...)`, so `Extensions/Json` uses it.
- Every message keeps unknown fields and writes them back on encode. `Proto.unknown_fields(*message)` returns them as wire bytes. A message holds one pointer (`proto_extra`) for them and for its decode storage, so a message with neither costs 8 bytes.

To set a oneof: `c.via.which = .EMAIL; c.via.email = "ada@example.com";`. Free the old member first if it owns memory.

### Syntax and features

`syntax = "proto3"`, `syntax = "proto2"` and `edition = "2023"` or `"2024"` all resolve to one set of features per field:

- `field_presence`: `EXPLICIT`, `IMPLICIT` or `LEGACY_REQUIRED`.
- `enum_type`: `OPEN` or `CLOSED`.
- `repeated_field_encoding`: `PACKED` or `EXPANDED`.
- `utf8_validation`: `VERIFY` or `NONE`. Strings are checked in proto3 and editions, not in proto2.
- `message_encoding`: `LENGTH_PREFIXED` or `DELIMITED`, the group encoding.
- `json_format`: read and ignored.

proto2 and proto3 have fixed defaults for these. In editions, `option features.x = ...` on a file, message, field, oneof or enum overrides them for everything inside.

## Runtime

| Proc | Does |
| --- | --- |
| `encode(value)` | bytes and `Error`: one exact-size allocation, or `.TOO_LARGE` past 2 GiB - 1 |
| `encode_into(*[..] u8, value)` | appends; on error the destination is unchanged |
| `size(value)` | encoded size in bytes |
| `decode(T, bytes, options)` | value plus `Error`; a failed decode frees what it made and returns zero |
| `merge(*value, bytes, options)` | protobuf merge: scalars replace, repeated append, messages merge, map keys replace |
| `free_protobuf(*value)` | releases a decoded message; safe to call twice. An `Error` owns nothing: `path` and `message` live in temporary storage |
| `error_text(error)` | the error on one line |
| `equal(a, b)` | deep, including unknown fields |
| `to_json(value, options)` | proto3 JSON text and `Error` |
| `write_json(*String_Builder, value, options)` | appends the JSON |
| `from_json(T, text, options)`, `merge_json(*value, text, options)` | read proto3 JSON; a failed read frees what it made |

`Decode_Options`:

- `max_depth` (100).
- `max_size` (2 GiB - 1).
- `borrow`: strings and bytes point into the input, which must outlive the value. `free_protobuf` leaves them alone, so any allocator works.
- `discard_unknown`.
- `skip_utf8`: accept `string` fields without checking that they are UTF-8. This is faster on text-heavy messages, but a string may then hold any bytes, so keep the check for input you do not trust.

`Error` has:

- `kind`: `.TRUNCATED`, `.BAD_TAG`, `.BAD_WIRE_TYPE`, `.BAD_GROUP`, `.VARINT_TOO_LONG`, `.TOO_DEEP`, `.TOO_LARGE`, `.BAD_UTF8`, `.FIELD_ZERO`, and for JSON `.BAD_JSON`, `.BAD_VALUE`, `.UNKNOWN_FIELD`, `.DUPLICATE_FIELD`, `.UNKNOWN_TYPE`.
- `offset`.
- `path`, for example `address.lines[2]`.
- `message`, from JSON.

An `Error` owns nothing: `path` and `message` live in temporary storage and stay valid till the next reset.

### Extensions

Each `extend` field becomes a constant, in its package or inside the message that declares it. Its value lives in the extended message's unknown fields, so decode, encode, merge and equality carry it with no extra work:

```jai
Proto.set(*base, Api.ext.label, "hi");
label, found := Proto.get(*base, Api.ext.label);
Proto.add(*base, Api.ext.nums, 3);
nums := Proto.get(*base, Api.ext.nums);   // [..] s32
defer Proto.free_protobuf(*nums);
```

- `get` returns the value and whether it was there. It returns the `[default = ...]` when the value is absent. A repeated extension returns every element, packed or not. The last scalar wins and message occurrences merge.
- `set`, `add` and `clear` rewrite the unknown bytes. `has` tests for a value.
- Strings and bytes from `get` point into the message's unknown fields. They are valid until the message changes or is freed. Free a message value with `Proto.free_protobuf`.
- Extension strings are UTF-8 checked while decoding, like normal fields.
- The schema checks extension numbers against the `extensions` ranges and rejects duplicates, across imports too.
- In JSON, an extension is a `"[pkg.extension]"` key after the regular fields. Only extensions declared in the extendee's own schema module are known there.
- `discard_unknown` drops extension values. `message_set_wire_format` is not supported.

### JSON

```jai
text, error := Proto.to_json(person);
back, read_error := Proto.from_json(Api.Person, text);
```

Output follows the proto3 JSON mapping: lowerCamelCase keys (or `json_name`), 64-bit integers as strings, enums by name, bytes as base64, and fields in declaration order. Fields with implicit presence print only when non-default. Input also takes the `.proto` field names, numbers for enums, and quoted or plain numbers.

The well-known types use their own forms:

- Timestamp is RFC 3339.
- Duration is `"1.500s"`.
- FieldMask is one string.
- The wrappers are bare values.
- Struct, Value and ListValue are plain JSON.
- An Any prints `@type` and the message's fields, so the reader needs to know its types. Pass `registry = Api.proto_registry`. Each schema module generates one, listing every message.

`Json_Options`:

- `emit_defaults`: print default and empty fields too.
- `proto_names`: keys are the `.proto` names.
- `enum_numbers`: enums print as numbers.
- `pretty`: indent by two spaces.
- `ignore_unknown_fields`: skip unknown keys and unknown enum names instead of failing.
- `max_depth` (100), `registry`.

JSON costs nothing until a program calls it. The codec for a message is built from its Jai type on first use, and a schema module only adds a few notes and the registry.

### Memory

A copying decode allocates a handful of blocks, not one allocation per field. Strings and bytes are copied into chunks that grow with the input, never more than the bytes left to read. Repeated fields and nested messages come from an arena owned by the top-level message. Decoding 2,000 tracing spans makes 18 allocations. A `borrow` decode uses the same arena and makes 14.

- Free only the top-level value. Nested messages, repeated fields and decoded strings are views into its blocks. Do not free them, and do not move them into another message.
- `merge` and decoding into an existing value add blocks. Values from earlier decodes stay valid until `free_protobuf`.
- Assigning a field directly is fine if the new value is your own allocation from the same allocator. To take a string or bytes from another decoded message, copy it with `Proto.set_string(*owner, *owner.field, value)` or `Proto.set_bytes`. A replaced value that lives in a block is never freed early.
- A message you build by hand frees field by field, as before.

## Generated gRPC services

Message-only generation is the default and does not import Http or Tls. To emit [gRPC services](grpc.md), use one of:

- `GRPC = true` on a Schema import,
- `Generate_Options.grpc = true` with `protobuf_generate`,
- `--grpc` in the standalone `stdlib/Extensions/Protobuf/tools/gen.jai` command.

When `GRPC` is false, service bodies are skipped.

- Service and method options are parsed, and endpoints must resolve to visible messages.
- Independent client and server streaming flags support all four RPC cardinalities.
- Original package, service and method names define wire paths. Jai identifier escaping does not change them.
- Service, member and package collisions are reported at schema locations.
- Generated transport is native-only.

Each service exposes typed client and server contexts, method descriptors, unary call conveniences and a `Handlers` and `register` server API. Handlers and their state belong to the caller and must outlive all registered requests. Generated adapters use the same message types and the common Grpc runtime. They do not regenerate a separate Schema module or duplicate framing.

See the [independent peer procedure](../tools/grpc-interop.md) for the required generated-client and generated-server interoperability matrix.

## Not supported

- Editions newer than 2024. Unknown features are a schema error. Custom feature extensions (`pb.cpp` and the like) are ignored.
- `service` blocks produce no code unless `GRPC` is on (see above).
- The text format and reflection.

## Conformance and speed

`tools/protobuf_conformance/run.py` runs Google's `conformance_test_runner` (protobuf 37.0) against this module, on Linux:

```sh
PYTHONPATH=tools python3 tools/protobuf_conformance/run.py
```

It downloads the release with the abseil and jsoncpp it needs (all SHA-256 checked), builds the runner with CMake and runs it, all inside the `tools/bench` sandbox (`bwrap`): no network, no home directory, no repository. `tools/protobuf_conformance/testee.jai` is the program the runner drives over stdin and stdout. It generates the test messages from the release's own `.proto` files, and runs with `--maximum_edition 2024 --enforce_recommended`.

Every binary test (proto2, proto3 and editions) and every JSON test in both directions passes (5,786 passed), and `failure_list.txt` is empty. The testee reports what it does not support as skipped: the 4 tests on the unstable edition, which is newer than 2024, and all 909 tests of the text format suite. The `protobuf conformance` workflow runs it nightly.

`jacket bench --path stdlib/Extensions/Protobuf` has a case per shape (mixed messages, packed numbers, deep nesting, logs, spans, schema generation) and mode (encode, size, owned or borrowed decode, UTF-8 checking on and off, proto3 and plain JSON). Use `jacket bench --path stdlib/Extensions/Protobuf --interp generation` for generation in the interpreter.

A nightly job in `.github/workflows/fuzz.yml` fuzzes the binary and JSON decoders under ASan (`tools/fuzz/properties/Protobuf.jai`).

## Real-world schemas

`tools/protobuf_schemas` fetches hash-pinned public schemas (ONNX, OpenTelemetry, Pub/Sub, TensorFlow, Kubernetes, googleapis, Envoy and others, listed in `schemas.json`). For each it generates the code in the interpreter, builds an `-O2` program that round-trips a message, and reports generation time, build time and emitted Jai size. Every variant must generate, compile and round-trip.

```sh
python3 -I tools/protobuf_schemas/fetch.py
python3 -I tools/protobuf_schemas/measure.py --jaic target/release/jaic --json out.json
```

Schemas are cached in `target/protobuf-schemas`, and scratch output goes to `target/protobuf-schemas-out` (`--cache`, `--out`, `$PROTOBUF_SCHEMAS_CACHE`). `--protoc` and `--jai-protobuf` add sandboxed protoc and jai-protobuf rows; they need `--protoc-path` or `$PROTOC`, and `--protobuf-src` or `$PROTOBUF_SRC`. `--cxx-include DIR` adds extra C++ headers.

## Changing it

- **Grammar:** `Schema/lexer.jai` and `Schema/parser.jai`.
- **Schema checks and naming:** `Schema/resolve.jai`.
- **Features and syntax defaults:** `Schema/features.jai`. A new edition is a new set of defaults there.
- **What a message generates:** `Schema/emit.jai`.
- **Wire primitives, bounds, depth and UTF-8:** `wire.jai`.
- **Decode memory:** `storage.jai` (chunk sizes, arena growth, which frees are skipped). Run the ownership tests in `tests/suite.jai` and compare peak memory with `bench.jai` after any change.
- **Well-known types:** `Schema/well_known/schemas.jai`, as our own text.
- **Generated size:** keep it small. Every program that imports a schema compiles what `emit.jai` writes, so new per-field logic goes into a runtime helper, not into the generated text.
- **Tests:** `stdlib/Extensions/Protobuf/tests/` (hex fixtures, spec cases and Fuzz properties), with schema errors in `negative/`.

### How generation works

- **Generation:** `Schema/module.jai` runs `#insert #run` over the module parameters. Each file is lexed and parsed, and imports are loaded into one graph, deduplicated by real path. Then `resolve.jai` handles scoping, names and checks, and `emit.jai` writes the Jai.
- **Generated code:** each message gets constants `proto_size`, `proto_encode`, `proto_merge`, `proto_free` and `proto_equal`. `Proto.encode(T)` calls `T.proto_encode`, so one runtime serves every schema module. A field is one call to a polymorphic runtime helper (`size_field`, `encode_field` and so on) with the tag folded to a constant. Map entries share one `Entry_Codec(K, V, ...)`.
- **Encoding:** a size pass fills a cache of nested message sizes, then one exact-size write runs front to back.
- **Decoding:** a loop per message checks tags in field order, then falls back to a switch on the field number. Every length is checked against the bytes left before anything is sliced or allocated. Copied payloads and the decode arena live in `storage.jai`. A top-level message's `proto_extra` record links its blocks; the record sits in the first block, and a nested message gets one only when it has unknown fields.
