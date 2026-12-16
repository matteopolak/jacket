// A static if tests a value known when compiling, not a runtime variable.
#import "Basic";

main :: () {
    flag := true;

    #if flag {
        print("on\n");
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use local `flag` in a compile-time expression"
