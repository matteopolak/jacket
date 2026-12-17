# Changing Typed TOML

Notes for changing the code behind [Typed TOML](../../../extensions/toml-typed.md).

- A new option: parse it in `read_leaf` (`generate.jai`), then use it in `emit_read`, `generate_descend` or the encoders.
- A new field type: add a `toml_read_*` helper in `decode.jai` and a case in `emit_read`, `emit_write` and `emit_free`. A type that is a table of its own, like `Table`, also needs a branch in `generate_descend`, `generate_finish` and the encoders. `emit_step` decides what a key does once it reached a place.
- The declaration rules live in `toml_enter`. The parser's `toml_parent` and `toml_header` in `reader.jai` state the same rules for the document, so change both together.
- Limits count what is read. `max_nodes` counts values and tables, `max_depth` counts nested arrays and inline tables, and `max_retained_bytes` counts the decoded strings. `tests/writer-depth.jai` compares the reader and writer at every limit.
- Tests are in `stdlib/Extensions/Toml/tests/typed.jai`, plus `typed-shapes.jai`, `typed-maps.jai`, `error-paths.jai`, `unknown-wide.jai` and `writer-limits.jai`. They also check that decoding leaves no allocation behind, on success or failure.
