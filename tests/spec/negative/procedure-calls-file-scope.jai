// A call is an imperative statement, so it is allowed only in a procedure body.
#import "Basic";

f :: () {}

f();

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "not allowed at file scope"
