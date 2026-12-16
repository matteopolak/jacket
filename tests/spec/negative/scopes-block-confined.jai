#import "Basic";

main :: () {
    {
        inner := 1;
    }
    print("%\n", inner);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `inner`"
