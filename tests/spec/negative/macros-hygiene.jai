// A name declared inside a macro does not reach the caller.
#import "Basic";

declares :: () #expand {
    inner := 5;
}

main :: () {
    declares();
    print("%\n", inner);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `inner`"
