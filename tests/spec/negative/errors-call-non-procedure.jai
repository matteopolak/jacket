#import "Basic";

main :: () {
    n := 5;
    print("%\n", n(1));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot call a value of type s64"
