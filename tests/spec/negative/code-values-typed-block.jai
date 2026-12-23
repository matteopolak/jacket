// `#code,typed` takes an expression.
main :: () {
    block :: #code,typed { value := 1; };
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`#code,typed` takes an expression, not a statement or a block"
