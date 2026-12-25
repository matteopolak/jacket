// Runs a program to its end and returns how it ended: `(process_result, output_string, error_string, timeout_reached)`.
//
// The first of `args` is the program: on Unix targets it is searched for on `PATH` unless it has a slash, and the rest are its
// arguments. No shell is involved, so `*`, `$` and `>` are just text; run `/bin/sh -c "..."` for those. The program starts in
// `working_directory` when one is given. Its standard input is closed at once, so a program that reads it sees end of file.
//
// - A program that cannot be started gives `FAILED_TO_LAUNCH` and empty strings.
// - With `capture_and_return_output` its standard output and error come back in `output_string` and `error_string`, new
//   strings from `context.allocator` that the caller frees, also when empty. Without it they are `""` literals, not to be freed,
//   and the child writes to this program's own output.
// - With `print_captured_output` the captured text is also written out as it arrives.
// - With `timeout_ms` of `0` or more the program is killed when that time has passed, and `timeout_reached` is `true`; the
//   result then says how the kill ended it (`SIGNALED` with `9` on Unix targets). `-1` waits for ever.
// - A program that ends in time is not a timeout, even when something it started keeps its output open: the call reads until
//   the time is up and returns what it has, with `timeout_reached` `false`.
// - Output is read while the program runs, so a program that writes more than a pipe holds does not block.
//
// `arg_quoting` is for Windows, see `Process_Argument_Quoting`.
//
// ```jai,only(linux, macos)
// result, out, err, timed_out := run_command("/bin/sh", "-c", "printf copper; printf blue >&2; exit 7", capture_and_return_output = true, timeout_ms = 5000);
// assert(!timed_out && result.type == .EXITED && result.exit_code == 7);
// assert(out == "copper" && err == "blue");
// free(out);
// free(err);
//
// result, out, err, timed_out = run_command("/bin/sleep", "30", timeout_ms = 20);
// assert(timed_out && result.type == .SIGNALED && result.signal == 9);
//
// result, out, err, timed_out = run_command("/jai-doc-no-such-program");
// assert(result.type == .FAILED_TO_LAUNCH);
// ```
// Where the system cannot say how the program ended, as on Unix in a program that ignores `SIGCHLD`, an error is logged
// and the result is empty (`UNSTARTED`); the output is still returned.
//
// Sources: [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 1:40:21], [@corruptmemory/jai-wayland, first.jai:355], [@gabrielmfern/forbear, build.jai:480]
run_command :: (args: ..string, working_directory := "", capture_and_return_output := false, print_captured_output := false, timeout_ms := -1, arg_quoting := Process_Argument_Quoting.QUOTE_IF_NEEDED) -> (process_result: Process_Result, output_string := "", error_string := "", timeout_reached := false) {
    process: Process;
    if !create_process(*process, ..args, working_directory = working_directory, capture_and_return_output = capture_and_return_output, arg_quoting = arg_quoting)
        return Process_Result.{ type = .FAILED_TO_LAUNCH }, "", "", false;

    defer deinit(*process);
    close_pipe(*process.input);
    output: String_Builder;
    errors: String_Builder;

    defer free_buffers(*output);
    defer free_buffers(*errors);
    deadline: s64;

    if timeout_ms >= 0 {
        now, ok := clock_milliseconds();
        if !ok {
            cancel_or_report(*process);
            success, result := get_process_result(*process, -1);
            assert(success, "process status unavailable after clock failure");
            return result, "", "", false;
        }

        deadline = now + min(timeout_ms, 0x7fffffffffffffff - now);
    }

    timed_out := false;
    result: Process_Result;
    // Reads left once the program has ended and the time is up: 1 MiB from each pipe, the most one holds by default.
    last_reads := 64;
    // The system could not say how the program ended: its number may be another program's now, so it is left alone.
    lost := false;

    while true {
        if !lost {
            success, current := get_process_result(*process, 0);

            if success result = current;
            else {
                lost = true;
                context.logger("process result read failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
            }
        }

        finished := lost || result.type == .EXITED || result.type == .SIGNALED;
        if finished && (!capture_and_return_output || (process.output.eof && process.error.eof)) break;

        wait_time: s64 = 20;
        time_up := false;

        if timeout_ms >= 0 {
            now, ok := clock_milliseconds();
            if !ok {
                cancel_or_report(*process);
                break;
            }

            remaining := deadline - now;

            time_up = remaining <= 0;

            if time_up {
                if !finished {
                    timed_out = true;
                    cancel_or_report(*process);
                    break;
                }

                // Something the program started still holds a pipe. Take what is already there and stop.
                if last_reads == 0 break;

                last_reads -= 1;
            }

            wait_time = clamp(remaining, 0, wait_time);
        }

        // With both pipes at their end there is only the program itself to wait for.
        if capture_and_return_output && !(process.output.eof && process.error.eof) {
            stdout: [16384] u8;
            stderr: [16384] u8;
            read_ok, out_count, error_count := read_from_process(*process, stdout, stderr, wait_time);

            append(*output, stdout.data, out_count);
            append(*errors, stderr.data, error_count);

            if output.failed || errors.failed {
                cancel_or_report(*process);
                assert(false, "process output capture allocation failed");
            }

            if print_captured_output {
                write_string(string.{ out_count, stdout.data });
                write_string(string.{ error_count, stderr.data }, true);
            }

            if !read_ok {
                context.logger("process output read failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
                cancel_or_report(*process);
                break;
            }

            if time_up && out_count == 0 && error_count == 0 break;
        } else {
            success, current := get_process_result(*process, wait_time);
            if success result = current;
            else {
                context.logger("process result read failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
                lost = true;
                break;
            }
        }
    }

    success, terminal := get_process_result(*process, -1);

    result = ifx success then terminal else Process_Result.{};
    if capture_and_return_output return result, builder_to_string(*output), builder_to_string(*errors), timed_out;

    return result, "", "", timed_out;
}

// `run_command` with the answer in the order older programs read it: whether the program ran to its end, its exit code, and
// its output and error text. `success` is `false` when the program could not be started, was killed by a signal or by the
// timeout; `exit_code` is then `-1`. The arguments and the output strings are those of `run_command`, and the caller frees
// the strings the same way.
//
// ```jai,only(linux, macos)
// success, exit_code, out, err := os_run_command("/bin/sh", "-c", "printf copper; exit 3", capture_and_return_output = true);
// assert(success && exit_code == 3 && out == "copper");
// free(out);
// free(err);
// ```
// Sources: [@onelivesleft/jai-cookbook, compiling/windows_application.jai:249], [@kevinw/jai-shooter, first.jai:80], [@nafonso/netrix, build.jai:142]
os_run_command :: (args: ..string, working_directory := "", capture_and_return_output := false, print_captured_output := false, timeout_ms := -1, arg_quoting := Process_Argument_Quoting.QUOTE_IF_NEEDED) -> (success: bool, exit_code: s32, output_string := "", error_string := "") {
    result, output, errors, timed_out := run_command(..args, working_directory = working_directory, capture_and_return_output = capture_and_return_output, print_captured_output = print_captured_output, timeout_ms = timeout_ms, arg_quoting = arg_quoting);

    if timed_out || result.type != .EXITED return false, -1, output, errors;

    return true, result.exit_code, output, errors;
}
