// A macro cannot be stored in a variable.
#import "Basic";

mac :: (x: int) #expand {
    print("%\n", x);
}

main :: () {
    f := mac;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot be used as a procedure value"
