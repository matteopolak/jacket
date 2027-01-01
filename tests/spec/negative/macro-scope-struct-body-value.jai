// Page: docs/spec/macros/macro-scope.md, "Repetition". A local of a macro used in a struct body is
// never set when the program runs, so its value has to be a constant.
#import "Basic";

next :: () -> int { return 1; }

add :: () #expand {
    value := next();
}

S :: struct { add(); }

main :: () {
    s: S;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a value in a macro used in a struct body must be a constant"
