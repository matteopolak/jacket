#import "Basic";

apply :: (f: () -> int) -> int {
    return f();
}

main :: () {
    base := 5;
    print("%\n", apply(() -> int {
        return base + 1;
    }));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot access local `base` of an enclosing procedure"
