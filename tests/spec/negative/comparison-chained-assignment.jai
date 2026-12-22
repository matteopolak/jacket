// An assignment has no value, so assignments do not chain.

main :: () {
    i, j: int;
    i = j = 5;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "an assignment has no value"
