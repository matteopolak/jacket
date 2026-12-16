// A name given in a return statement must select a named return value of the procedure.
#import "Basic";

pair :: () -> (first: int, second: int) {
    return first = 1, third = 2;
}

main :: () {
    pair();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no return value named `third`"
