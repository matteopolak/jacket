// Starting programs, feeding them input and collecting their output and exit status.
//
// `run_command` is the short way: it runs a program to its end, optionally with a time limit and with its output
// captured, and returns how it ended. `create_process` starts one that you then drive yourself with
// `write_to_process`, `read_from_process`, `get_process_result` and `kill_process`, and release with `deinit`.
// No shell is involved: the arguments go to the program as they are, so use `/bin/sh -c` when you want shell syntax.
// `break_command_into_strings`, `get_quoted_command_string` and `append_quoted` handle command-line text.
//
// Unix targets (Linux, macOS) report a signal-killed child as `SIGNALED`, and a program that cannot be started as a failed launch, also
// under an emulator that runs a `clone` as a `fork`; macOS asks the system to start the program with `posix_spawnp`, other targets start it
// from a short-lived copy of this program that replaces itself; Windows builds one command line, and reports everything as `EXITED`. A child
// started with `kill_process_if_parent_exits` (the default) does not outlive this program: it is killed when the program ends
// through `exit` or by returning from `main`, and as soon as the system closes the program's pipes after the program is killed or crashes. There is
// no wasm backend.
//
// ```jai,only(linux, macos)
// result, out, err, timed_out := run_command("/bin/sh", "-c", "printf hello", capture_and_return_output = true, timeout_ms = 5000);
// assert(!timed_out && result.type == .EXITED && result.exit_code == 0);
// assert(out == "hello");
// free(out);
// free(err);
// ```

#assert OS == .WINDOWS || OS == .MACOS || OS == .IOS || OS == .LINUX || OS == .ANDROID;

#load "arguments.jai";
#load "run.jai";

#if OS == .WINDOWS {
    #load "windows-types.jai";
    #load "windows.jai";
    #load "windows-native.jai";
} else {
    #load "types.jai";
    #load "launch.jai";
    #load "io.jai";
}

#scope_module
#import "Basic";
#import "internal/process-environment";
System :: #import "System";

#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api/kernel";
    Windows_Errors :: #import "internal/bindings/windows-api/errors";
} else {
    Posix_Api_Errno :: #import "internal/bindings/posix/errno";
    Posix_Api_Set_Errno :: #import "internal/errno-write";
    Posix_Api_Files :: #import "internal/bindings/posix/files";
    Posix_Api_Poll :: #import "internal/bindings/posix/poll";
    Posix_Api_Process :: #import "internal/bindings/posix/process";
    Posix_Api_Signals :: #import "internal/bindings/posix/signals";
    Posix_Api_Stdlib :: #import "internal/bindings/posix/stdlib";
    #if OS == .MACOS || OS == .IOS Posix_Api_Platform :: #import "internal/bindings/posix/platform";
    Posix_Api_Time :: #import "internal/bindings/posix/time";
    Posix_Api_Types :: #import "internal/bindings/posix/types";
}
