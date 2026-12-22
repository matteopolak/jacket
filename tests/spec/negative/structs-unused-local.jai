// A struct declared in a body is checked though nothing uses it.

main :: () {
    Unused :: struct { x: Nope; }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `Nope`"
