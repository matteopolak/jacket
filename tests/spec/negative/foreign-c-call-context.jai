#import "Basic";

from_c :: () #c_call {
    print("%\n", context.allocator);
}

main :: () {
    from_c();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`context` is not available here (procedure is #c_call or #no_context; use push_context)"
