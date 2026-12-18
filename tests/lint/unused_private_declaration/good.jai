#import "Basic";

#scope_file

LIMIT :: 64;

Counter :: struct {
    value: int;
}

Mode :: enum {
    SLOW;
    FAST;
}

bump :: (c: *Counter) {
    c.value += 1;
}

pick :: (m: Mode) -> int {
    if m == .FAST return LIMIT;
    return 1;
}

// Read by name: the build system, `for` and the debugger find these.
build :: () {}

Tagged :: struct {
    id: int;
} @Reflect

on_exit :: () #c_call {}

// A test and a benchmark are entry points; what only they call is used.
helper_for_tests :: () {}
helper_for_benchmarks :: () {}

private_check :: () {
    helper_for_tests();
} @test
private_speed :: () {
    helper_for_benchmarks();
} @bench

#scope_export

visible :: () {}

main :: () {
    c: Counter;
    bump(*c);
    print("%\n", pick(.SLOW) + c.value);
}
