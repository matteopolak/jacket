#import "Basic";

main :: () {
    count: 5;
    print("%\n", count);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected a type, found constant 5 of type s64"
