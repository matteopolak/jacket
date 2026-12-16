// The same holds at file scope.
#import "Basic";

x := 1;
x := 2;

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "`x` is already declared in this scope"
