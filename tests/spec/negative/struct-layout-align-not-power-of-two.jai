Odd :: struct #align 24 {
    a: s64;
}

main :: () {
    s: Odd;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a struct's alignment must be a power of two, not 24"
