# Spec conformance tests

One program per page of the [language reference](../../docs/language/index.md), named after the page (`structs.jai` for `structs.md`). Each program checks the rules of its page with `assert`, in the page's order, and a comment before each group names the rule it checks.

A rule that must be rejected gets a file in `negative/` named `<page>-<rule>.jai`, with a row in `manifest.json` named `negative/<page>-<rule>` that gives `"mode": "check-fail"` and the `error_contains` text.

`jaic_sweep.py regressions` runs these with the compiler regressions; case ids start with `spec/`.
