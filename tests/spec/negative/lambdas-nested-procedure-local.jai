#import "Basic";

main :: () {
    base := 5;

    add_base :: (x: int) -> int {
        return x + base;
    }

    print("%\n", add_base(1));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot access local `base` of an enclosing procedure"
