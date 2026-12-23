// The remainder by a literal zero cannot run either.

main :: () {
    value := 7;
    value %= 0;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the divisor is a literal zero"
