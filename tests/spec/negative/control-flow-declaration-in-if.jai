// An `if` condition cannot contain a declaration.
#import "Basic";

main :: () {
    if x := 3 print("%\n", x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "an `if` condition cannot declare `x`"
