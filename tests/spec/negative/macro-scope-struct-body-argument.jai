// Page: docs/spec/macros/macro-scope.md, "Repetition". A macro used in a struct body is never run,
// so an argument that only runs would be dropped.
#import "Basic";

next :: () -> int { return 1; }

add :: (value: int) #expand {
    `x: int;
}

S :: struct { add(next()); }

main :: () {
    s: S;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a value in a macro used in a struct body must be a constant"
