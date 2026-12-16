// An array is true in an `if` condition only; elsewhere it does not convert to `bool`.
#import "Basic";

main :: () {
    view: [] int;
    ok: bool = view;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "type mismatch: expected `bool`, found `[] s64`"
