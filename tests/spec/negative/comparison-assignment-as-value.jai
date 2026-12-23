// An assignment has no value to declare a variable from.

main :: () {
    i: int;
    k := (i = 9);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "an assignment has no value"
