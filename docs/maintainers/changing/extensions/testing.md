# Changing Testing

Notes for changing the code behind [Testing](../../../extensions/testing.md).

- Source files: `checks.jai`, `compare.jai`, `cases.jai`, `snapshots.jai`, `property.jai`, `shrink.jai`, `tracking.jai` and `runner.jai`.
- New check: build it in `checks.jai` on `report_failure(loc, message)`. Add a `require_` form if it can fail. Add a test in `tests/checks.jai` with `@should_fail(word)` for its message.
- Snapshot printing and location: `write_value` and `snapshot_path`. Changing either invalidates stored snapshots.
- New generated value kind: `make_value` (and `unsupported`) in `property.jai`, then `smaller_values` in `shrink.jai`. Changing the number sequence for existing seeds needs a changelog line, since bug reports keep seeds.
- Comparison and messages: `values_equal` and `describe_difference` in `compare.jai`.
- Compile-time results are text: `run_compile_time` writes and `replay_compile_time` reads, so a new event kind needs a case in both. `registry_source` in `Discovery/module.jai` generates the `#run`.
- Case naming and argument spreading: `case_names`, `label_source` and `call_source` in `cases.jai`. They run in `#insert`.
- New note: `crates/jacket/src/test/options.rs` (except `@allow_leaks`, which Discovery also turns into a `Test_Flags` bit). New record kind: `record` in `runner.jai`, and `Demux` and `State` in `crates/jacket/src/test/exec.rs`.
- Benchmarks (`@bench`) live in `bench.jai` and run under [jacket bench](../../../tools/jacket-bench.md). `black_box` is a compiler intrinsic ([intrinsics](../../../language/intrinsics.md)).
- Extensions tests that count allocations (leak and ownership scenarios in Deflate, Image, Json and Variant) use `Tally` and `tally_proc` from `Extensions/Testing`, which count allocations in a program that the test runner does not run.
- The module's own tests are in `stdlib/Extensions/Testing/tests`. Run `jacket test` there natively, with `--interp`, and for wasm.
