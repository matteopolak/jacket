// Jai callers must remain named and unwindable across an actual SDK fault.
Env_Output :: #import "Extensions/Environment";
Compiler_Output :: #import "Compiler";

#program_export "platform_io_fault_leaf"
fault_leaf :: no_inline () -> u64 #c_call {
    value := native_fault();
    return cast(u64) value + 1;
}

#program_export "platform_io_fault_middle"
fault_middle :: no_inline () -> u64 #c_call {
    value := fault_leaf();
    return value + 1;
}

main :: () {
    Win.SetErrorMode(Win.GetErrorMode() | 2);

    #if CPU == .X64 {
        addresses: [2] u64 = .[cast(u64) cast(*void) fault_leaf, cast(u64) cast(*void) fault_middle];
        for address: addresses {
            image_base: u64;
            assert(Win.RtlLookupFunctionEntry(address, *image_base, null) != null,
                "native frame function is missing Windows unwind metadata");
        }
    }

    value := fault_middle();

    // If the actual fault disappears, the runner rejects this output and exit.
    print("fault unexpectedly returned %\n", value);
}

#scope_file
Win :: #import "Windows";
#import "Basic";

#run Compiler_Output.compiler_add_library_search_directory(Env_Output.output_path("platform-io-tests"));

sdk :: #library "platform_io_fault_sdk";
native_fault :: () -> u32 #foreign sdk "platform_io_native_fault";
