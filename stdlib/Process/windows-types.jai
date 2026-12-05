#scope_module
// The system part of a `Process.Pipe`: the pipe handle (`INVALID_HANDLE_VALUE` when there is none) and the overlapped record its
// reads and writes use. Read it, but let the procedures of this module do the closing.
//
// ```jai,only(windows)
// process: Process;
// ok, result := get_process_result(*process, 0);
// assert(ok && result.type == .UNSTARTED);
// ```
Pipe_Platform :: struct {
    handle: Windows_Api.HANDLE = Windows_Api.INVALID_HANDLE_VALUE;
    overlapped: *Windows_Api.OVERLAPPED;
}
#scope_export

#scope_module
// The system part of a `Process`: the job object that holds the child (so it can be killed with its descendants), and the
// `PROCESS_INFORMATION` with its handles and ids.
//
// ```jai,only(windows)
// process: Process;
// ok, result := get_process_result(*process, 0);
// assert(ok && result.type == .UNSTARTED);
// ```
Process_Platform :: struct {
    job_handle: Windows_Api.HANDLE = Windows_Api.INVALID_HANDLE_VALUE;
    info: Windows_Api.PROCESS_INFORMATION;
}
#scope_export

// A child process and its pipes. Make an empty one (`process: Process;`), start it with `create_process`, and release it with `deinit`.
//
// - `input` is a pipe to the child's standard input, written with `write_to_process`. It is always there.
// - `output` and `error` are pipes from its standard output and error, read with `read_from_process` or `read_pipe`.
//   They exist only when `capture_and_return_output` was set; otherwise the child shares this program's own output.
// - `eof` on a pipe turns `true` once the child has closed its end and everything has been read.
//
// A zero `Process` has not started, and `get_process_result` says `UNSTARTED` for it.
//
// ```jai,only(windows)
// process: Process;
// ok, result := get_process_result(*process, 0);
// assert(ok && result.type == .UNSTARTED);
// ```
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:57:49], [@breush/sloubi-chess, src/display/uci.jai:5], [@rubenbala/uppies, src/platform/platform_linux.jai:512]
Process :: struct {
    input: Pipe;
    output: Pipe;
    error: Pipe;
    using platform_specific: Process_Platform;
    Pipe :: struct {
        using platform_specific: Pipe_Platform;
        eof: bool;
    }
}

// How far a process has got, as `Process_Result.type`: `UNSTARTED` (nothing was created), `STILL_RUNNING`, `FAILED_TO_LAUNCH`
// (`run_command` could not start the program) and `EXITED` with its `exit_code`. `SIGNALED` is never produced on Windows; a
// process that was killed is `EXITED`.
//
// ```jai,only(windows)
// result, _, _, _ := run_command("cmd.exe", "/c", "exit 3", timeout_ms = 5000);
// assert(result.type == .EXITED && result.exit_code == 3);
// ```
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 1:48:33], [@corruptmemory/jai-wayland, first.jai:362], [@gmoshkin/dotfiles, jai/aliases.jai:76]
Process_Result_Type :: enum s32 {
    UNSTARTED :: 0;
    STILL_RUNNING :: 1;
    FAILED_TO_LAUNCH :: 2;
    EXITED :: 3;
    SIGNALED :: 4;
}

// How a process ended: the `type`, the `exit_code` when it `.EXITED` (`-1` otherwise) and the `signal`, which is always `0` on Windows.
//
// ```jai,only(windows)
// result: Process_Result;
// assert(result.type == .UNSTARTED && result.exit_code == -1);
// ```
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 1:48:00], [@jblow-stream-2022-11-01-delivering-value-people, 0:45:30], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:18:58]
Process_Result :: struct {
    type: Process_Result_Type;
    exit_code: s32 = -1;
    signal: s32;
}

// Whether `create_process` and `run_command` put quotes around the arguments they are given. Windows starts a program from one
// command-line string, so the arguments are joined into it.
//
// `QUOTE_IF_NEEDED` (the default) quotes an argument that has spaces, tabs, quotes or is empty, with the escaping that most programs
// (those using the C runtime's rules) undo. `NEVER_QUOTE` joins the arguments with spaces as they are, for a caller who has
// built the command line, or whose program has its own rules.
//
// ```jai,only(windows)
// result, out, err, timed_out := run_command("cmd.exe", "/c", "echo", "a", capture_and_return_output = true, timeout_ms = 5000);
// assert(!timed_out && result.type == .EXITED);
// free(out);
// free(err);
// ```
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 1:48:33], [@jblow-stream-2022-11-01-delivering-value-people, 0:51:30], [@n00bmind/dumpty, src/app.jai:1745]
Process_Argument_Quoting :: enum {
    QUOTE_IF_NEEDED :: 0;
    NEVER_QUOTE :: 1;
}

#scope_file
Windows_Api :: #import "internal/bindings/windows-api";
