#import "Basic";

outer :: () {
    hidden :: () -> int {
        return 1;
    }
}

main :: () {
    outer();
    print("%\n", hidden());
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `hidden`"
