# Changing jaifmt (Jai formatter)

Notes for changing the code behind [jaifmt (Jai formatter)](../../../tools/jaifmt.md).

The module `stdlib/Extensions/Jai_Format/` holds:

- `lexer.jai`: the same token boundaries as `crates/jaic-syntax/src/lexer.rs`, but comments are tokens and each token records the whitespace before it.
- `format.jai`: `plan_lines` decides line breaks, then the emit loop writes each line with indentation from a stack of frames and zero or one space between tokens (`spacing_rule`).
- `config.jai`: `[format]` parsing and ignore globs, for standalone use and the browser. `Format_Config` carries `@toml(...)` notes (range, error message, skipped fields), and the file is read with [typed TOML decoding](../../../extensions/toml-typed.md). A new setting is one field with a note, plus a line in `move_setting` and `FORMAT_KEYS`.
- `project.jai`: the upward search for the governing `jacket.toml`.
- `range.jai`: `--range` and `format_range`. The file is lexed and cut into top-level statements, which end at a `;`, at a `}` that closes a body without `;`, `else` or a note after it, or at a `#scope_*` line. Statements the byte range overlaps are formatted as a text of their own and spliced back. Everything else is copied byte for byte. The region grows to take statements that share a line with it, and an empty range picks the statement it sits in. A range in no statement, or after a `// jaifmt: off`, changes nothing. Blank lines between the region and its neighbours are kept as written, and an error is reported against the region, not the file.

The command-line front end is `jaifmt/main.jai`. `format_batch` (`jaifmt/batch.jai`) reads, formats and writes each file independently. Config files are resolved before the workers start, because the config cache and its warnings are not thread-safe. `jaifmt/tests/batch-order.jai` checks that a parallel run gives the same results as a serial one.

Doc examples: `format_doc_examples_in` formats each block as a separate text (a file if the block declares `main`, else a procedure body that is unwrapped again). It checks tokens with `check_equivalent` and the whole file with `same_code_tokens`. `parse_config` checks each `[doc.format]` key like a `[format]` one and records it in `Format_Config.doc_format` (`key`, `value` as written). `doc_example_config` applies them in file order to a copy of the config. The file parser, `--set`, the browser formatter and the language server all go through `parse_config` and `format_apply_setting`. The safety check is `check_equivalent`, and the nesting limit is `nesting_limit_offset` and `MAX_NESTING` (`separate_statements` recurses once per block).

- **Spacing:** add to `spacing_rule` above the rules it overrides, plus a line in `stdlib/Extensions/Jai_Format/tests/fixtures/spacing.in.jai`.
- **A blank-line option:** change `statement_wants_blank`, add a field in `Format_Config`, an `apply_key` arm and a `FORMAT_KEYS` entry, the matching entry in `FORMAT_SETTINGS` and `Format` in `crates/jacket-config/src/schema.rs` (the sync test `jai_format_sync.rs` fails until they agree), and a `stmt-*` golden case.
- **Line structure:** `plan_lines`. Any break it adds or removes must be accepted by `break_change_allowed`, which may accept only breaks the parser ignores.
- **Indentation:** `line_indent`, `track`, `starts_statement`.
- **Lexer:** mirror `crates/jaic-syntax/src/lexer.rs` (`crates/jaic/tests/formatter_lexer.rs` fails on drift). If the parser starts depending on whitespace somewhere new, teach `check_equivalent`.
- **Rules page:** the ```` ```jai after ```` blocks in [Format rules](../../../tools/jaifmt-rules.md) are checked. The golden test (`Jai_Format/tests/golden.jai`) formats each ```` ```jai before ```` block with the settings named after `after` and fails if the output differs, so change the page when you change the output.
- **Golden tests:** `Jai_Format/tests/fixtures/<name>.in.jai` must format to `<name>.out.jai`. Run `jaic stdlib/Extensions/Jai_Format/tests/golden.jai -interp`. Regenerate with `-- --bless` and review the diff.
- **Glob matching:** `PathPattern` in `crates/jacket-config/src/pattern.rs` and `glob_path_match` in `Jai_Format/config.jai` both run `tests/glob/cases.txt`. CI runs `--check stdlib tests benchmarks tools jaifmt examples`.
- **Moving `jaifmt/`:** CI, `nix/jaifmt.nix`, `tools/browser/build_scripting_wasm.py`, `tools/dev/build_pgo.py`, the wasm check scripts and the jaic-cli tests name its files.
- **Keep the module free** of file access, threads and `#foreign` calls. The playground can't run them.
