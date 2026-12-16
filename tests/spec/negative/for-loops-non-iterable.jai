#import "Basic";

main :: () {
    flag := true;
    for flag {
        print("%\n", it);
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot iterate over a value of type bool"
