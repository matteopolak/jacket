// Runs `adb` with `command_args` and returns whether it exited with status 0.
//
// Returns the success flag, the captured standard output and error (both owned by the caller), and the exit
// code (0 when the process did not exit normally). Finds `adb` in the SDK's `platform-tools` on first use and
// starts the `adb` server before every call. With `device_serial` empty the call targets `adb_device_serial`
// when that is set. For `shell` commands, each argument containing a space is wrapped in double quotes unless
// `try_and_escape_spaces_in_shell_arguments` is false. A missing command or `adb`, or a failed server start,
// returns false; the server start failure also fails an assertion.
// Sources: [@spanzeri/jai-slang-bindings, test/build_android.jai:196]
adb :: (command_args: ..string, device_serial := "", log_adb_command_errors := false, print_captured_output := false, loc := #caller_location, try_and_escape_spaces_in_shell_arguments := true) -> (bool, output_string := "", error_string := "", exit_code := 0) {
    C :: #import "Process";

    if command_args.count == 0 {
        context.logger("ADB requires a command\n", context.logger_data, Log_Info.{ common_flags = .ERROR, location = loc });
        return false, "", "", 0;
    }

    if Tc___adb_path.count == 0 {
        found, path := Tc_is_adb_installed();
        if !found {
            context.logger("Android SDK ADB executable was not found\n", context.logger_data, Log_Info.{ common_flags = .ERROR, location = loc });
            return false, "", "", 0;
        }

        if !retain_adb_path(path) return false, "", "", 0;
    }

    // Startup is an essential operation, never an optional assertion argument.
    startup, startup_output, startup_errors, startup_timeout := C.run_command(Tc___adb_path, "start-server", capture_and_return_output = true);

    free(startup_output);
    free(startup_errors);

    if startup.type != .EXITED || startup.exit_code != 0 || startup_timeout {
        adb_failure("ADB server startup failed");
        return false, "", "", 0;
    }

    arguments: [..] string;
    escaped: [..] string;

    defer array_free(arguments);

    defer {
        for value: escaped free(value);
        array_free(escaped);
    }

    array_add(*arguments, Tc___adb_path);
    serial := ifx device_serial.count > 0 then device_serial else Tc_adb_device_serial;
    if serial.count > 0 {
        array_add(*arguments, "-s");
        array_add(*arguments, serial);
    }

    shell := command_args.count > 0 && command_args[0] == "shell";

    for argument, index: command_args {
        if shell && index > 0 && try_and_escape_spaces_in_shell_arguments {
            converted := escape_spaces(argument);
            array_add(*escaped, converted);
            array_add(*arguments, converted);
        } else array_add(*arguments, argument);
    }

    result, output, errors, timed_out := C.run_command(..arguments, capture_and_return_output = true,
        print_captured_output = print_captured_output || Tc_adb_be_verbose);
    success := result.type == .EXITED && result.exit_code == 0 && !timed_out;
    code := ifx result.type == .EXITED then result.exit_code else 0;

    if !success && log_adb_command_errors {
        context.logger("ADB command failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR, location = loc });
        if errors.count > 0 context.logger(errors, context.logger_data, Log_Info.{ common_flags = .ERROR, location = loc });
    }

    return success, output, errors, code;
}

#scope_module
#import "Basic";

adb_failure :: (message: string) {
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
}

#scope_file

cached_adb_path: string;
cached_adb_allocator: Allocator;

retain_adb_path :: (path: string) -> bool {
    allocator := context.default_allocator;
    if !allocator.proc {
        adb_failure("ADB cache requires a durable default allocator");
        return false;
    }

    copy: string;

    {
        push_allocator(allocator);
        copy = copy_string(path);
    }

    if copy.count != path.count || (path.count > 0 && !copy.data) return false;

    if cached_adb_path.data {
        push_allocator(cached_adb_allocator);
        free(cached_adb_path);
    }

    cached_adb_path = copy;
    cached_adb_allocator = allocator;
    Tc___adb_path = copy;

    return true;
}

escape_spaces :: (text: string) -> string {
    spaces: s64;
    for byte: text if byte == 32 spaces += 1;

    if spaces == 0 return copy_string(text);

    result := alloc_string(text.count + 2);
    index: s64;
    result[index] = 34;
    index += 1;

    for byte: text {
        result[index] = byte;
        index += 1;
    }

    result[index] = 34;

    return result;
}

#scope_file
#import "internal/android-toolchain";
