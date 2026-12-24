#import "Basic";
Process :: #import "Process";
File :: #import "File";

// Starts the program at `path` with `args`, waits for it, and logs an error when it cannot be started, is stopped by a signal or exits with a nonzero code.
//
// The path is made absolute first and is launched as given: on Windows it names the `.exe` file itself.
launch_program :: (path: string, args: [] string) {
    absolute, resolved := File.get_absolute_path(path);

    defer free(absolute);

    if !resolved {
        log_failure("Autorun executable path cannot be resolved\n");
        return;
    }

    command: [..] string;

    defer array_free(command);

    array_reserve(*command, args.count + 1);
    array_add(*command, absolute);
    array_add(*command, ..args);

    status, output, errors, timed_out := Process.run_command(..command);

    defer free(output);
    defer free(errors);

    if status.type == .EXITED && status.exit_code == 0 && !timed_out return;
    if status.type == .FAILED_TO_LAUNCH return; // `create_process` has logged the program and the reason.

    message := sprint("Autorun process failed: type %, exit %, signal %\n", cast(s64) status.type, status.exit_code, status.signal);

    defer free(message);

    log_failure(message);
}

#scope_file

log_failure :: (text: string) {
    context.logger(text, context.logger_data, Log_Info.{ common_flags = .ERROR });
}
