// A constant in a body is checked though nothing uses it.

main :: () {
    Unused :: nope + 1;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `nope`"
