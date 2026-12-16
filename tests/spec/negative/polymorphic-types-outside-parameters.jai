// A `$` declaration is allowed only in a procedure's parameter list.
#import "Basic";

main :: () {
    x: $T = 1;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `T`"
