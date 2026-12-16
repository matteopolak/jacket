#import "Basic";

main :: () {
    count := 1;
    count := 2;
    print("%\n", count);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`count` is already declared in this scope"
