# Changing gRPC

Notes for changing the code behind [gRPC](../../../extensions/grpc.md).

- Keep envelope logic in `wire.jai`, metadata and status rules in their codec files, call ownership and deadlines in `call.jai`, and routing in `server.jai`.
- Http owns the opaque exchange and stream engine. gRPC must not reach into private H2 types.
- Extend schema syntax, resolution and emission together, and preserve original wire names and one shared message graph.
- Generated code must delegate transport semantics to the runtime rather than copy framing or cancellation logic.
- Run the module tests with `jacket test` and the [independent peer matrix](../../tools/grpc-interop.md), which also covers pinned peers and the benchmark method.
- Framing and metadata fuzz properties live in `fuzz/stdlib/properties/Grpc.jai`.
- The module is discovered automatically and listed in `tests/compiler/optimized-modules.txt` for the optimized sanitizer sweep.
- Dependencies are Basic, String, Base64, Deflate, Protobuf and the Http codecs. Native transport also uses Http, Tls, Io and the pinned MbedTLS native archive, plus platform trust libraries where needed. Independent grpcio and protoc packages are test dependencies only.
