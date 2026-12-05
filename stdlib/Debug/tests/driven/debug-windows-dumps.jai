// Native-ready public Windows fixture; the SDK C cross-check checks dump contents.
#import "Basic";
D :: #import "Debug";
N :: #import "Debug"(USE_GRAPHICS = false);

main :: () {
    #assert OS == .WINDOWS;
    #assert !#exists(D.init_crash_handler_thread);
    #assert !#exists(N.interactive_assert);
    assert(*D.crash_handler == *N.crash_handler);
    assert(*D.ignored_asserts == *N.ignored_asserts);
    if D.is_debugger_present() assert(D.attach_to_debugger());

    print("ok\n");
}
