#import "Basic";

main :: () {
    local := 5;
    twice :: #run local * 2;
    print("%\n", twice);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use local `local` in a compile-time expression: its value is only known at runtime"
