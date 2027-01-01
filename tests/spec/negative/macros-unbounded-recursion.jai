// A recursive macro must have a bounded expansion.
// Page: docs/spec/macros/macros.md, "Overloading and recursion".
forever :: (n: int) -> int #expand {
    return forever(n + 1);
}

main :: () {
    x := forever(0);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "macro expansion is too deeply nested"
