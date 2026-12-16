// Subscripting a value that is not an array is an error.
#import "Basic";

main :: () {
    count := 5;
    print("%\n", count[0]);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot index a value of type s64"
