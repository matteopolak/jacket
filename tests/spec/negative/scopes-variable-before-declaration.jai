// In an imperative scope a variable cannot be used before its declaration.
#import "Basic";

main :: () {
    y := x + 1;
    x := 2;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `x`"
