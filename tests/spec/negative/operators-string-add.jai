// The addition operator does not concatenate strings.
#import "Basic";

main :: () {
    a := "x";
    b := "y";
    c := a + b;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "operator + is not defined for string"
