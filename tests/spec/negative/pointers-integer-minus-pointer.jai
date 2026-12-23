// A pointer cannot be taken from an integer.

main :: () {
    value := 1;
    address := *value;
    other := 1 - address;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `*s64`, found `s64`"
