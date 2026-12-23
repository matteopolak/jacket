// The name comes before the type.

main :: () {
    int x = 5;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the name comes first: `x: int = 5;`"
