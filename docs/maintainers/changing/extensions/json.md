# Changing Json

Notes for changing the code behind [Json](../../../extensions/json.md).

- **Runtime option.** Add the field to `Json_Options`, copy it onto `Json_Reader` in `reader_init`, and test `r.<field>` in the code `generate_decoder` emits.
- **Wrapper type** (like `Json_Field` or `Variant`). Add an `is_*` helper, cases in `emit_encode`, `emit_decode` and `emit_free`, and the top-level checks in the generators. Variant code is in `variant.jai`.
- **Attribute.** Parse it in `collect_leaves` (`generate.jai`), carry it on `Leaf`, and emit it in both generators. A new owning type needs `emit_free`, or failed decodes leak (`tests/leaks.jai`).
- **Query field kinds** need a `Pair_Kind` and a case in `generate_pair_kinds`.
- **Writer.** A reserved window is valid only until the next append; write at most what you reserved, then `builder_commit`. `tests/encode.jai` pins output text exactly.
- **Vector paths** stay behind `simd_enabled()` and must match scalar results (`tests/differential.jai`). `pow5.jai` and `pow10.jai` are generated; their headers say how.
- **Tree mode.** `Json_Writer` (`tree`, `root`, `frames`) and `Json_Reader` (`tree`, `cur`, `frames`) each have a tree mode in which the usual procedures build or read nodes, so `with=` handlers and variants work unchanged. Variants rewind through `Json_Mark`, which saves the tree position too. `frames` is an `Inline_Stack` holding 16 levels inline; it spills to the heap only for deeper documents, so a shallow encode or typical decode allocates nothing for it.
- **JSONTestSuite cases** are fetched, not committed: `tools/json_conformance/fetch.py` writes `target/json-conformance/cases.txt` and `jacket test` runs it first.
- **Benchmarks.** `json_benches` emits one procedure per input, type, scan mode and operation; extend that matrix for a new workload. Keep input generation, file reads and pre-decoding before the `for b` loop.
