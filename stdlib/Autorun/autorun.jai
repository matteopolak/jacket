// Runs the program at `executable_path_without_extension` with `args` and logs an error if it can't be started
// or does not exit successfully.
//
// The path is made absolute first. On Windows, `.exe` is added when the exact path does not exist and has no
// such ending.
run_native :: (executable_path_without_extension: string, args: [] string) {
    path := copy_string(executable_path_without_extension);

    defer free(path);

    #if OS == .WINDOWS {
        if !Files.file_exists(path) && !Text.ends_with(path, ".exe") {
            free(path);
            path = sprint("%.exe", executable_path_without_extension);
        }
    }

    absolute, resolved := File.get_absolute_path(path);

    defer free(absolute);

    if !resolved {
        context.logger("Autorun executable path cannot be resolved\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return;
    }

    words: [..] string;

    defer array_free(words);
    array_add(*words, absolute);
    array_add(*words, ..args);

    result, output, errors, timed := Process.run_command(..words);

    defer free(output);
    defer free(errors);
    if result.type == .EXITED && result.exit_code == 0 && !timed return;

    diagnostic := sprint("Autorun process failed: type %, exit %, signal %\n", cast(s64) result.type, result.exit_code, result.signal);

    defer free(diagnostic);
    context.logger(diagnostic, context.logger_data, Log_Info.{ common_flags = .ERROR });
}

// Runs the executable built by workspace `w` with `args`.
//
// The path is `output_path/output_executable_name`, or just the name when that is absolute. A workspace whose
// output is not an executable is skipped with a log message.
// Sources: [@corruptmemory/jai-wayland, first.jai:301], [@corruptmemory/jai-http, first.jai:211], [@spvky/negative-zero, build.jai:101]
run_build_result_of_workspace :: (w: Workspace, args: [] string = .[]) {
    options := C.get_build_options(w);
    if options.output_type != .EXECUTABLE {
        context.logger("Autorun skipped a non-executable workspace\n", context.logger_data, .{});
        return;
    }

    executable: string;
    if Text.is_absolute_path(options.output_executable_name) executable = copy_string(options.output_executable_name);
    else executable = sprint("%/%", #ifx options.output_path.count > 0 then options.output_path else ".", options.output_executable_name);

    defer free(executable);
    run_native(executable, args);
}

// Returns the plugin. Every call returns the same object; nothing is allocated.
// Sources: [@clorl/graph.jai, .build/.added_strings_w1.jai:24], [@hankik/hank_modules, _tests/.build/.added_strings_w1.jai:24]
get_plugin :: () -> *Plugin {
    return *singleton;
}

// Starts the plugin with a copy of `options` as the arguments for the program, replacing any earlier ones, and
// returns true.
init :: (_p: *Plugin, options: [] string) -> bool {
    shutdown(_p);
    _p.allocator = context.allocator;
    for option: options array_add(*_p.arguments, copy_string(option));
    return true;
}

// Runs the executable when `message` reports that the plugin's workspace completed without error. Other
// messages are ignored.
message :: (_p: *Plugin, message: *C.Message) {
    if message.kind != .COMPLETE || message.workspace != _p.base.workspace return;
    completed := cast(*C.Message_Complete) message;
    if completed.error_code != .NONE return;
    run_build_result_of_workspace(message.workspace, _p.arguments);
}

// Frees the stored arguments so the plugin can be started again.
shutdown :: (_p: *Plugin) {
    for argument: _p.arguments _p.allocator.proc(.FREE, 0, argument.count, argument.data, _p.allocator.data);

    array_free(_p.arguments);
    _p.arguments.count = 0;
    _p.arguments.allocated = 0;
    _p.arguments.data = null;
    _p.arguments.allocator = .{};
}

#scope_file
#import "Basic";
C :: #import "Compiler";
Process :: #import "Process";

Plugin :: struct {
    #as using base: C.Metaprogram_Plugin;
    arguments: [..] string;
    allocator: Allocator;
}

singleton: Plugin = .{ base = .{ init = initialize_plugin, message = receive_message, shutdown = shut_down_plugin } };

initialize_plugin :: (p: *C.Metaprogram_Plugin, options: [] string) -> bool {
    return init(cast(*Plugin) p, options);
}

receive_message :: (p: *C.Metaprogram_Plugin, event: *C.Message) {
    message(cast(*Plugin) p, event);
}

shut_down_plugin :: (p: *C.Metaprogram_Plugin) {
    shutdown(cast(*Plugin) p);
}

File :: #import "File";
Files :: #import "File_Utilities";
Text :: #import "String";
