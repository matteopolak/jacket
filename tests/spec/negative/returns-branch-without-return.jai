#import "Basic";

sometimes :: (x: int) -> int {
    if x > 0 {
        return 1;
    }
}

main :: () {
    sometimes(1);
}

// test.warning_contains: "not all control paths return a value"
