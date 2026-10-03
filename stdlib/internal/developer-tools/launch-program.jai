#import "Basic";
Process :: #import "Process";
File :: #import "File";
Files :: #import "File_Utilities";
Text :: #import "String";

// Starts the program at `path` with `args`, waits for it, and logs an error when it cannot be started, is stopped by a signal or exits with a nonzero code.
//
// The path is made absolute first. On Windows `.exe` is added when `path` does not exist and does not end with it.
launch_program :: (path: string, args: [] string) {
    candidate := with_executable_ending(path);

    defer free(candidate);

    absolute, resolved := File.get_absolute_path(candidate);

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

    message := sprint("Autorun process failed: type %, exit %, signal %\n", cast(s64) status.type, status.exit_code, status.signal);

    defer free(message);

    log_failure(message);
}

#scope_file

log_failure :: (text: string) {
    context.logger(text, context.logger_data, Log_Info.{ common_flags = .ERROR });
}

// A copy of `path`, with `.exe` appended on Windows when that is how the file is named on disk.
with_executable_ending :: (path: string) -> string {
    #if OS == .WINDOWS {
        if !Files.file_exists(path) && !Text.ends_with(path, ".exe") return sprint("%.exe", path);
    }

    return copy_string(path);
}
