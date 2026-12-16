// A named argument that matches no parameter is rejected.
#import "Basic";

describe :: (a: int, b := 2) -> int {
    return a + b;
}

main :: () {
    print("%\n", describe(1, missing = 3));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `describe`: no parameter named `missing`"
