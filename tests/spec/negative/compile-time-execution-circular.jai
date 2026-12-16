// A compile-time call that needs a value that only exists after the call has run is a circular dependency.
#import "Basic";

VALUE :: #run compute();

compute :: () -> int {
    return VALUE + 1;
}

main :: () {
    print("%\n", VALUE);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`compute` is needed at compile time while it is still being compiled"
