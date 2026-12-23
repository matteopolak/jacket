// A `#c_call` procedure has one result.

pair :: () -> int, int #c_call {
    return 1, 2;
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "the C calling convention returns one"
