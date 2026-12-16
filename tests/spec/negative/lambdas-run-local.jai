#import "Basic";

main :: () {
    base := 5;
    value :: #run (() -> int {
        return base;
    })();

    print("%\n", value);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot access local `base` of an enclosing procedure"
