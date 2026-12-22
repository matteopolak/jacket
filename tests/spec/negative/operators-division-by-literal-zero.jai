// Integer division by a literal zero cannot run.

main :: () {
    value := 7;
    bad := value / 0;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the divisor is a literal zero"
