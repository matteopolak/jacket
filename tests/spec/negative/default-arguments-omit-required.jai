// A parameter without a default cannot be left out, even when a later one has a default.
#import "Basic";

describe :: (a: int, b: int, c := 3) -> int {
    return a + b + c;
}

main :: () {
    print("%\n", describe(1));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `describe`: missing argument for parameter `b`"
