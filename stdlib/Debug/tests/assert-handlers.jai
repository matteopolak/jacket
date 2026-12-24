// test: only(.LINUX,.MACOS,.WINDOWS)
// Ours: the assert handlers Debug offers install as `context.assertion_failed`, and each lets the program go on.
#import "Basic";
D :: #import "Debug"(USE_GRAPHICS = false);

main :: () {
    context.assertion_failed = D.no_assert;
    assert(false, "ignored");

    context.assertion_failed = D.print_assert;
    assert(false, "printed");

    context.assertion_failed = D.trace_assert;
    assert(false, "traced");

    print("ok\n");
}

//= stdout
//| ok
