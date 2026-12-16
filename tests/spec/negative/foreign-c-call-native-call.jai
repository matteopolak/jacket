#import "Basic";

native :: () {
    print("native\n");
}

from_c :: () #c_call {
    native();
}

main :: () {
    from_c();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot call `native` without a context (use push_context in #c_call code)"
