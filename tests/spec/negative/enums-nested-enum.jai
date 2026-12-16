// An enum nested inside another enum is not a member value.
Outer :: enum {
    A;
    B :: enum {
        X;
    };
}

main :: () {
}

// test.mode: "check-fail"
// test.diagnostic_contains: "enum value must be an integer constant, found type enum"
