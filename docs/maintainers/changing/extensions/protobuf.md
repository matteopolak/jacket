# Changing Protobuf

Notes for changing the code behind [Protobuf](../../../extensions/protobuf.md).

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
