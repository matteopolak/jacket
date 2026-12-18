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
// missing := run("/jai-doc-no-such-program");
// defer free_run(*missing);
// assert(missing.status == .NOT_STARTED);
// ```
run :: (args: ..string, working_directory := "", timeout_ms := -1) -> Run_Result {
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
// with false, and this program goes on as before. On Windows, which cannot replace a running program, it always
// returns false.
//
// ```jai,only(linux, macos)
// assert(!replace_process("/jai-doc-no-such-program"));
// assert(!replace_process());
// ```
replace_process :: (args: ..string) -> bool {
    if !args.count return false;

    #if OS == .WINDOWS {
        return false;
    } else {
        argv := NewArray(args.count + 1, *u8,, temp);
        for args argv[it_index] = temp_c_string(it);

        Posix_Files.execvp(argv[0], argv.data); // returns only on failure
        return false;
    }
}

#scope_file
Process :: #import "Process";
#if OS != .WINDOWS Posix_Files :: #import "internal/bindings/posix/files";
