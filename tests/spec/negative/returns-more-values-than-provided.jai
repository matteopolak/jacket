#import "Basic";

provides_one :: () -> int {
    return 1;
}

main :: () {
    a, b := provides_one();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "2 names but the call returns 1 value"
