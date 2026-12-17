# Changing UUID

Notes for changing the code behind [UUID](../../../extensions/uuid.md).

Text and layout logic, bounded name hashing and the atomic v7 state live in `module.jai`.

- Keep version and variant rewriting in one place.
- When changing monotonicity, preserve the atomic timestamp and counter pair.
- Extend `tests/uuid.jai`, which embeds the Appendix A and B vectors and checks rejection offsets, allocation balance, JSON and map integration.
- `tests/conformance.jai` reads the examples of RFC 9562 (every version of its appendices, the namespace IDs, and the integer form) and the `uuid` strings of the JSON Schema Test Suite from the RFC and suite files `tools/conformance/uuid/fetch.py` pins. `jacket test` runs it when the data is missing.

```sh
jacket test --path stdlib/Extensions/Uuid
jacket test --path stdlib/Extensions/Uuid --interp
jailint -D warnings stdlib/Extensions/Uuid/module.jai stdlib/Extensions/Uuid/tests/*.jai stdlib/Extensions/Uuid/benches/bench.jai
jacket bench --path stdlib/Extensions/Uuid
python3 stdlib/Extensions/Uuid/bench/reference.py
```

The reference benchmark needs Python with `uuid.uuid7` for its v7 comparison.
