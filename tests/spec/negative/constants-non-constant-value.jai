// The value of a constant declaration must itself be constant.
#import "Basic";

main :: () {
    runtime := 4;
    LIMIT :: runtime * 2;
    print("%\n", LIMIT);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use local `runtime` in a compile-time expression: its value is only known at runtime"
