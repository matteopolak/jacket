// `break` is valid only inside a loop.
#import "Basic";

main :: () {
    print("before\n");
    break;
}

// test.mode: "check-fail"
// test.diagnostic_contains: "break outside of a loop"
