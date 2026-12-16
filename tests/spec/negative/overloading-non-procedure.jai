// A constant that is not a procedure cannot join an overload list.
#import "Basic";

f :: (a: int) -> int {
    return 1;
}

f :: 5;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "already declared in this scope"
