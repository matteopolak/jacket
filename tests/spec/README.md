# Spec conformance tests

One program per page of the [language reference](../../docs/language/index.md), named after the page (`structs.jai` for `structs.md`). Each program checks the rules of its page with `assert`, in the page's order, and a comment before each group names the rule it checks.

A rule that must be rejected gets a file in `negative/` named `<page>-<rule>.jai`, and these lines at its end, which make it a case named `negative/<page>-<rule>`:

```
// test.mode: "check-fail"
// test.diagnostic_contains: "text the error must contain"
```

`jaic_sweep.py regressions` runs these with the compiler regressions; case ids start with `spec/`.
