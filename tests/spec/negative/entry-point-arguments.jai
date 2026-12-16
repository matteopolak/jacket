#import "Basic";

main :: (x: int) {
    print("%\n", x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`main` must not take parameters"
