// Runs the executable built by workspace `w` with `args`.
//
// The path is `output_path/output_executable_name`, or just the name when that is absolute. A workspace whose
// output is not an executable is skipped with a log message.
// Sources: [@corruptmemory/jai-wayland, first.jai:301], [@corruptmemory/jai-http, first.jai:211], [@spvky/negative-zero, build.jai:101]
run_build_result_of_workspace :: (w: Workspace, args: [] string = .[]) {
    options := C.get_build_options(w);

    defer array_free(options.import_path);

    if options.output_type != .EXECUTABLE {
        context.logger("Autorun skipped a non-executable workspace\n", context.logger_data, .{});
        return;
    }

    executable: string;
    if Text.is_absolute_path(options.output_executable_name) executable = copy_string(options.output_executable_name);
    else executable = sprint("%/%", #ifx options.output_path.count > 0 then options.output_path else ".", options.output_executable_name);

    defer free(executable);
    Launcher.launch_program(executable, args);
}

// Returns the plugin. Every call returns the same object; nothing is allocated.
// Sources: [@irvingwash/mechjet, build.jai:1], [@alecgoncharow/tinyrenderer-jai, build.jai:493]
get_plugin :: () -> *Plugin {
    return *singleton;
}

#scope_file
#import "Basic";
C :: #import "Compiler";

Plugin :: struct {
    #as using base: C.Metaprogram_Plugin;
    arguments: [..] string;
    allocator: Allocator;
    // Whether this build wrote its executable. `jaic -check` writes none, and an executable from an earlier build
    // must not run in its place.
    executable_written: bool;
}

singleton: Plugin = .{ base = .{ init = initialize_plugin, message = receive_message, shutdown = shut_down_plugin } };

// Starts the plugin with a copy of `options` as the arguments for the program, replacing any earlier ones, and
// returns true.
initialize_plugin :: (p: *C.Metaprogram_Plugin, options: [] string) -> bool {
    shut_down_plugin(p);
    plugin := cast(*Plugin) p;
    plugin.allocator = context.allocator;
    plugin.executable_written = false;
    for option: options array_add(*plugin.arguments, copy_string(option));

    return true;
}

// Notes when the plugin's workspace wrote its executable, and runs it when the workspace completes without error.
// A build that wrote no executable runs nothing. Other events are ignored.
receive_message :: (p: *C.Metaprogram_Plugin, event: *C.Message) {
    if event.workspace != p.workspace return;

    plugin := cast(*Plugin) p;

    if event.kind == .PHASE {
        phase := cast(*C.Message_Phase) event;
        if phase.phase == .POST_WRITE_EXECUTABLE plugin.executable_written = !phase.executable_write_failed;
        return;
    }

    if event.kind != .COMPLETE return;

    completed := cast(*C.Message_Complete) event;
    if completed.error_code != .NONE || !plugin.executable_written return;

    run_build_result_of_workspace(event.workspace, plugin.arguments);
}

// Frees the stored arguments so the plugin can be started again.
shut_down_plugin :: (p: *C.Metaprogram_Plugin) {
    plugin := cast(*Plugin) p;
    for argument: plugin.arguments plugin.allocator.proc(.FREE, 0, argument.count, argument.data, plugin.allocator.data);

    plugin.executable_written = false;
    array_free(plugin.arguments);
    plugin.arguments.count = 0;
    plugin.arguments.allocated = 0;
    plugin.arguments.data = null;
    plugin.arguments.allocator = .{};
}

Launcher :: #import "internal/developer-tools/launch-program";
Text :: #import "String";
