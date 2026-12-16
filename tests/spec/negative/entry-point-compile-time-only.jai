#import "Basic";

main :: () #compile_time {
    print("ct\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`main` must not be compile-time only"
