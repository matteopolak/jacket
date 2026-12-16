// `#procedure_of_call` on a procedure that does not exist is an error.
#import "Basic";

main :: () {
    g :: #procedure_of_call missing(1);
    h := g;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `missing`"
