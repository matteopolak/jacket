// A struct has no `==` without an `operator ==`.

Pair :: struct { x: int; }

main :: () {
    a, b: Pair;
    same := a == b;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "operator == is not defined for Pair"
