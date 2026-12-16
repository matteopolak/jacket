#import "Basic";

main :: () {
    n := 10 / 0;
    print("%\n", n);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "division by zero in a constant expression"
