# Changing Regex

Notes for changing the code behind [Regex](../../../extensions/regex.md).

Sources are in `stdlib/Extensions/Regex/` (`syntax.jai`, `program.jai`, `search.jai`, `onepass.jai`, `nfa.jai`, `dfa.jai`, `generate.jai`), tests in `tests/`.

- **Syntax:** `parse_*` in `syntax.jai`. Add cases to `tests/matching.jai` and to the corpus generator's atoms.
- **Look-around assertion:** add it to `Look`, `look_holds` (`nfa.jai`), `look_holds_between` (`dfa.jai`) and `compute_byte_classes`.
- **Type inference:** `infer_kind`, `number_shape`, `groups_members`, `groups_fill`, `into_fill` in `generate.jai`. The emitted code is plain Jai text; print it to debug.
- **One-pass rules:** `explore` and `fill_state`. Never accept a conflicting pattern; a wrong table shows up in the differential test or the `fill_slots` assert.
- **Skips:** `dfa_skip` and its constants. A skip may only move to positions where no match can start; if unsure, return `state = UNKNOWN`.
- Keep `tests/differential.jai` passing (its cases are generated into `target/regex-differential/` when the tests run). Set `DEFAULT_STATE_LIMIT` to 3 temporarily to force the Pike VM.
- The corpus is not committed: `jacket test` runs `tools/corpus/gen_regex_corpus.py`, which builds the reference program with cargo (see `--help`). Unicode data is described in [Regex Unicode tables](../../tools/regex-unicode-tables.md).
