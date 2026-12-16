// A name can be declared once per scope.
#import "Basic";

main :: () {
    x := 1;
    x := 2;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`x` is already declared in this scope"
