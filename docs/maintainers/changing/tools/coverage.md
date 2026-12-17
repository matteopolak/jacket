# Changing Coverage

Notes for changing the code behind [Coverage](../../tools/coverage.md).

- To change granularity, edit `-sanitizer-coverage-level=` in `set_coverage_options`. The runtime and the tool assume one guard per pc-table row.
- The interpreter's line coverage is in `crates/jaic/src/interp/line_cover.rs`.
