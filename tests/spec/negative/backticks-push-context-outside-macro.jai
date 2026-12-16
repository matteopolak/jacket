// A backticked push_context outside a macro is an error.
#import "Basic";

main :: () {
    ctx := context;
    `push_context, defer_pop ctx;
    print("done\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a backticked `push_context` applies to a macro's caller, and this is not in a macro"
