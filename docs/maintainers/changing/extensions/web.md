# Changing Web

Notes for changing the code behind [Web](../../../extensions/web.md).

- Template parsing and the generated code are in `template.jai`; the generated code calls `compile_template` and `Template.*`. The HTML states are the `Mode` enum, and a new hole context needs a mode and an escape rule.
- New compile errors get a case in `tests/negative/` with its `//= stderr` section.
- Every public declaration needs a doc comment with an example. `jacket test stdlib/Extensions/Web` runs them and `tests/suite.jai`.
