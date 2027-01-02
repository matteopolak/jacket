// Compile-time tests: they run inside the compiler, and a failure there is a failed test.
#import "Basic";
#import "Extensions/Testing";

triangle :: (n: s64) -> s64 {
    sum := 0;
    for 1..n sum += it;

    return sum;
}

arithmetic_holds_in_the_compiler :: () {
    expect_equal(triangle(10), 55);
    expect_equal(#run triangle(4), 10);
} @Test @CompileTime

ct_takes_the_test :: (t: *Test) {
    log(t, "computed % at compile time", triangle(100));
    expect_equal(triangle(100), 5050);
} @Test @CompileTime

ct_runs_in_the_compiler :: () {
    expect(at_compile_time(), "this should run in the compiler");
} @Test @CompileTime

runtime_tests_do_not :: () {
    expect(!at_compile_time(), "this should run in the program");
} @Test

ct_skips :: (t: *Test) {
    skip(t, "not now");
    expect(false);
} @Test @CompileTime

ct_fails_with_its_check :: () {
    expect_equal(triangle(3), 7);
} @Test @CompileTime @ShouldFail(want:)

ct_fails_with_its_message :: () {
    expect(false, "compile_time_marker");
} @Test @CompileTime @ShouldFail(compile_time_marker)

ct_assertion_fails_the_test_not_the_build :: () {
    assert(triangle(2) == 4, "assertion_marker");
    expect(true);
} @Test @CompileTime @ShouldFail(assertion_marker)

ct_xfail :: () {
    expect_equal(1, 2);
} @Test @CompileTime @Xfail(known)

ct_continues_after_a_failed_check :: () {
    expect(false, "first");
    expect(false, "second");
} @Test @CompileTime @ShouldFail(second)

ct_cleanups_run :: (t: *Test) {
    cleanup(t, (data: *void) {}, null);
    expect(true);
} @Test @CompileTime
