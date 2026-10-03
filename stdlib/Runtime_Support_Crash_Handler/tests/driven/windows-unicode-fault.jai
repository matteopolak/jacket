// A native fault under a procedure whose name is not ASCII, so the crash provider writes that
// name in its stack. check_platform_io.py runs it with stderr on a pipe (the bytes must be exact)
// and on a console at code page 437 (the cells must show the characters).
Env_Output :: #import "Extensions/Environment";
Compiler_Output :: #import "Compiler";

unicode_fault_─_é :: no_inline () -> u32 {
    return native_fault() + 1;
}

main :: () {
    Win.SetErrorMode(Win.GetErrorMode() | 2);
    value := unicode_fault_─_é();

    // If the fault disappears, the runner rejects this output and exit.
    print("fault unexpectedly returned %\n", value);
}

#scope_file
Win :: #import "Windows";
#import "Basic";

#run Compiler_Output.compiler_add_library_search_directory(Env_Output.output_path("platform-io-tests"));

sdk :: #library "platform_io_fault_sdk";
native_fault :: () -> u32 #foreign sdk "platform_io_native_fault";
