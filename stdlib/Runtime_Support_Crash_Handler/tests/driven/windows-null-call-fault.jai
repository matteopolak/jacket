// A call through a null procedure pointer faults at address 0, in no module; the stack must
// still name the Jai callers.
#program_export "platform_io_null_call_leaf"
null_call_leaf :: no_inline () -> u64 #c_call {
    missing := cast(() -> u32 #c_call) Win.GetProcAddress(Win.GetModuleHandleA("kernel32.dll"), "platform_io_no_such_export");
    value := missing();
    return cast(u64) value + 1;
}

#program_export "platform_io_null_call_middle"
null_call_middle :: no_inline () -> u64 #c_call {
    value := null_call_leaf();
    return value + 1;
}

main :: () {
    Win.SetErrorMode(Win.GetErrorMode() | 2);
    value := null_call_middle();

    // If the fault disappears, the runner rejects this output and exit.
    print("null call unexpectedly returned %\n", value);
}

#scope_file
Win :: #import "Windows";
#import "Basic";
