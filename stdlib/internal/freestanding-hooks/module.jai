// The hooks a program with no operating system (`OS == .NONE`) sends its output, failures and
// exit through. Runtime_Support calls them and Extensions/Embedded sets them, so both import
// this one copy.

#assert OS == .NONE "internal/freestanding-hooks is for freestanding targets";

// Receives everything `write_string`, `print` and the failure reports write. The second argument
// is true for error output.
Console_Hook :: #type (text: string, to_standard_error: bool) #no_context;

// Called when the program cannot continue (a failed assert or check, or an allocation with no
// heap). It must not return; if it does, the program halts.
Panic_Hook :: #type (message: string) #no_context;

// Ends the run with the status. It must not return; if it does, the program halts.
Exit_Hook :: #type (status: s32) #no_context;

console_hook: Console_Hook;
panic_hook: Panic_Hook;
exit_hook: Exit_Hook;

// What the board says the program was started with (`Extensions/Embedded.set_arguments`).
program_arguments: [] string;

halt :: () #no_context {
    while true trap();
}

// Ends the run with `status` through the exit hook, then halts.
exit_program :: (status: s32) #no_context {
    if exit_hook exit_hook(status);
    halt();
}

// Stops the program: the panic hook, then a breakpoint loop.
panic :: (message: string) #no_context {
    if panic_hook {
        panic_hook(message);
    } else {
        write_string("panic: ", true);
        write_string(message, true);
        write_string("\n", true);
    }

    halt();
}

#scope_file

trap :: () #intrinsic "llvm.trap";
