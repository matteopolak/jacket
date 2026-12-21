// How a program run by `run` ended.
//
// - `EXITED`: it ended by itself; `code` has its exit code.
// - `SIGNALED`: a signal ended it (Unix targets only); `signal` has the number.
// - `TIMED_OUT`: it was still running when `timeout_ms` passed and was killed.
// - `NOT_STARTED`: the program could not be started (not found, not allowed, bad working directory).
Run_Status :: enum {
    EXITED;
    SIGNALED;
    TIMED_OUT;
    NOT_STARTED;
}

// What `run` found out about a program: how it ended, and the text it wrote.
//
// `out` and `err` are new strings, empty when the program wrote nothing or never started. Release both with `free_run`.
Run_Result :: struct {
    status: Run_Status;
    code: s32 = -1;
    signal: s32;
    out: string;
    err: string;
}

// Runs a program to its end and returns how it ended, with everything it wrote to its standard output and error.
//
// The first of `args` is the program, the rest are its arguments. On Unix targets the program is searched for on `PATH` unless it
// has a slash. No shell is involved, so `*`, `$` and `>` are just text; run `/bin/sh -c "..."` for those. The program starts in
// `working_directory` when one is given, and its standard input is closed, so reading it gives end of file. With `timeout_ms` of
// `0` or more the program is killed when that time has passed and the status is `TIMED_OUT`; `-1` waits for ever. The output is
// read while the program runs, so a program that writes a lot does not block.
//
// `environment` gives the program variables as `"NAME=value"` entries. Each replaces the inherited variable of that name (names
// are compared without regard to case on Windows) or adds it, and the last of two with one name wins. Only the program started
// gets them: this program's own environment is not changed. An entry without a name or without an `=` leaves the program not
// started.
//
// Release the result with `free_run`. A run that did not start still needs it, which is harmless.
//
// ```jai,only(linux, macos)
// result := run("/bin/sh", "-c", "printf copper; printf blue >&2; exit 7", timeout_ms = 5000);
// defer free_run(*result);
// assert(result.status == .EXITED && result.code == 7 && !succeeded(result));
// assert(result.out == "copper" && result.err == "blue");
//
// slow := run("/bin/sleep", "30", timeout_ms = 20);
// defer free_run(*slow);
// assert(slow.status == .TIMED_OUT);
//
// given := run("/bin/sh", "-c", "printf %s \"$JAI_DOC_CHILD_ONLY\"", environment = .["JAI_DOC_CHILD_ONLY=copper"]);
// defer free_run(*given);
// assert(given.out == "copper" && !has_environment_variable("JAI_DOC_CHILD_ONLY"));
//
// missing := run("/jai-doc-no-such-program");
// defer free_run(*missing);
// assert(missing.status == .NOT_STARTED);
// ```
run :: (args: ..string, working_directory := "", timeout_ms := -1, environment: [] string = .[]) -> Run_Result {
    pushed := swap_child_environment(environment);

    defer swap_child_environment(pushed);

    result, out, err, timed_out := Process.run_command(..args, working_directory = working_directory, capture_and_return_output = true, timeout_ms = timeout_ms);

    run_result := Run_Result.{ out = out, err = err };

    // `run_command` hands back an allocated empty string when the program wrote nothing; keep only text that needs freeing.
    if result.type != .FAILED_TO_LAUNCH {
        if !out.count free(out);
        if !err.count free(err);
        if !out.count run_result.out = "";
        if !err.count run_result.err = "";
    }

    if result.type == .FAILED_TO_LAUNCH {
        run_result.status = .NOT_STARTED;
    } else if timed_out {
        run_result.status = .TIMED_OUT;
    } else if result.type == .SIGNALED {
        run_result.status = .SIGNALED;
        run_result.signal = result.signal;
    } else {
        run_result.status = .EXITED;
        run_result.code = result.exit_code;
    }

    return run_result;
}

// Starts a program without waiting for it, for a caller that reads its output and its end as they come. `process` is a fresh
// `Process.Process` that stays where it is until `Process.deinit`; the first of `args` is the program, as for `run`, and the
// standard output and error are pipes to read when `capture_and_return_output` is set. `environment` is as for `run`. Returns
// false, with nothing running, when the program cannot be started or an entry of `environment` is malformed. The rest of
// the control (reading, waiting, killing) is that of `Process`.
//
// ```jai,only(linux, macos)
// Process :: #import "Process";
//
// process: Process.Process;
// assert(start_process(*process, "/bin/sh", "-c", "printf %s \"$JAI_DOC_STARTED\"", capture_and_return_output = true, environment = .["JAI_DOC_STARTED=blue"]));
// defer Process.deinit(*process);
//
// output: [16] u8;
// errors: [16] u8;
// ok, count, _ := Process.read_from_process(*process, output, errors, 5000);
// assert(ok && to_string(output.data, count) == "blue");
// ```
start_process :: (process: *Process.Process, args: ..string, working_directory := "", capture_and_return_output := false, environment: [] string = .[]) -> bool {
    pushed := swap_child_environment(environment);
    defer swap_child_environment(pushed);

    return Process.create_process(process, ..args, working_directory = working_directory, capture_and_return_output = capture_and_return_output);
}

// Whether the program ran to its end and exited with code 0.
succeeded :: (result: Run_Result) -> bool {
    return result.status == .EXITED && result.code == 0;
}

// Releases the text of a `run` result and clears it, so releasing twice does nothing.
free_run :: (result: *Run_Result) {
    if result.out.count free(result.out);
    if result.err.count free(result.err);

    result.out = "";
    result.err = "";
}

// Runs the program `args[0]` in place of this one, with `args` as its arguments. The process keeps its id, environment,
// working directory and standard streams, so a terminal or parent waiting for it waits for the new program. Use it to
// restart into a rebuilt executable. Files this program opened stay open in the new one unless they were opened
// close-on-exec, so release what you can first.
//
// The program is searched for on `PATH` unless it has a slash. It returns only when the program could not be started,
// with false, and this program goes on as before. Windows cannot replace a running program: there the new program runs
// as a child with the same environment and standard streams, and this one waits for it and ends with its exit code.
//
// ```jai,only(linux, macos)
// assert(!replace_process("/jai-doc-no-such-program"));
// assert(!replace_process());
// ```
replace_process :: (args: ..string) -> bool {
    if !args.count return false;

    #if OS == .WINDOWS {
        status := Process.run_command(..args);

        if status.type == .FAILED_TO_LAUNCH return false;

        exit(status.exit_code);

        return true;
    } else {
        argv := NewArray(args.count + 1, *u8,, temp);
        for args argv[it_index] = temp_c_string(it);

        Posix_Files.execvp(argv[0], argv.data); // returns only on failure
        return false;
    }
}

#scope_file
Process :: #import "Process";
#import "internal/process-environment";

#if OS != .WINDOWS Posix_Files :: #import "internal/bindings/posix/files";
