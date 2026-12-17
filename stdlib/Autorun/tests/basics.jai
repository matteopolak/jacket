// test: only(.LINUX,.MACOS,.WINDOWS) skip_on(mode = .CHECK, reason = "its #run runs the program it builds")
#import "Basic";
A :: #import "Autorun";
Launcher :: #import "internal/developer-tools/launch-program";
C :: #import "Compiler";
F :: #import "File";
#if OS == .WINDOWS P :: #import "Windows";
else P :: #import "POSIX";

process_id :: () -> u32 {
    #if OS == .WINDOWS return P.GetCurrentProcessId();
    else return cast(u32) P.getpid();
}

U :: #import "File_Utilities";
#import "Extensions/System";

errors: s64;
information: s64;

capture :: (text: string, data: *void, info: Log_Info) {
    assert(text.count > 0);
    if (info.common_flags & .ERROR) != 0 errors += 1;
    else information += 1;
}

// The name given to the build, with no extension; the file written has `.exe` on Windows.
CHILD_NAME :: #run -> string {
    return sprint("autorun-child-%", process_id());
};

CHILD_FILE :: #run -> string {
    return sprint("%%", CHILD_NAME, #ifx OS == .WINDOWS then ".exe" else "");
};

CHILD :: #string JAI
#import "Basic";
F :: #import "File";
main :: () {
    args := get_command_line_arguments();
    defer array_free(args);
    if args.count == 2 && args[1] == "--fail" exit(7);
    assert(args.count == 3);
    assert(F.write_entire_file(args[1],args[2]));
}
JAI

#run {
    output := output_path("portable-tests/autorun build");

    assert(F.make_directory_if_it_does_not_exist(output, true));
    workspace := C.compiler_create_workspace("autorun contract");
    options := C.get_build_options(workspace);
    options.output_path = output;
    executable_name := copy_string(CHILD_NAME);

    defer free(executable_name);
    options.output_executable_name = executable_name;
    C.set_build_options(options, workspace);
    C.compiler_begin_intercept(workspace);
    C.add_build_string(CHILD, workspace);
    marker := sprint("%/autorun-marker-%", output, process_id());

    defer free(marker);

    // A file named like the output without its extension is left over from a compiler that did not add one. The
    // build must still run the program it wrote.
    stale := sprint("%/%", output, executable_name);

    defer free(stale);
    #if OS == .WINDOWS assert(F.write_entire_file(stale, "not a program"));
    plugin := A.get_plugin();

    assert(plugin == A.get_plugin());
    base := cast(*C.Metaprogram_Plugin) plugin;
    base.workspace = workspace;
    arguments := string.[marker, "forwarded bytes"];

    assert(base.init(base, arguments));

    while true {
        message := C.compiler_wait_for_message();
        if message.kind == .COMPLETE {
            executable := sprint("%/%", output, CHILD_FILE);
            assert(U.file_exists(executable));
            free(executable);
        }

        base.message(base, message);

        if message.kind == .COMPLETE {
            assert((cast(*C.Message_Complete) message).error_code == .NONE);
            break;
        }
    }

    C.compiler_end_intercept(workspace);
    base.shutdown(base);
    content, loaded := F.read_entire_file(marker);

    assert(loaded && content == "forwarded bytes");
    free(content);
    assert(F.file_delete(marker));
    A.run_build_result_of_workspace(workspace, arguments);
    content, loaded = F.read_entire_file(marker);
    assert(loaded && content == "forwarded bytes");
    free(content);
    assert(F.file_delete(marker));

    #if OS == .WINDOWS {
        // The launcher runs the path it is given, not a guess at its extension.
        executable := sprint("%/%", output, CHILD_FILE);

        defer free(executable);
        Launcher.launch_program(executable, arguments);
        content, loaded = F.read_entire_file(marker);
        assert(loaded && content == "forwarded bytes");
        free(content);
        assert(F.file_delete(marker));
        assert(F.file_delete(stale));
    }

    // A build that wrote no executable (`jaic -check`) runs nothing, though an earlier build left one.
    assert(base.init(base, arguments));
    completion := C.Message_Complete.{ base = .{ kind = .COMPLETE, workspace = workspace } };

    base.message(base, *completion);
    _, loaded = F.read_entire_file(marker);
    assert(!loaded);
    base.shutdown(base);

    other := C.compiler_create_workspace("autorun non-executable");
    other_options := C.get_build_options(other);
    other_options.output_type = .NO_OUTPUT;
    C.set_build_options(other_options, other);
    scoped := context;
    scoped.logger = capture;
    push_context scoped {
        A.run_build_result_of_workspace(other);
    }

    assert(information == 1 && errors == 0);
}

main :: () {
    scoped := context;
    scoped.logger = capture;
    push_context scoped {
        Launcher.launch_program("/does-not-exist-portable-autorun", .[]);

        child := output_path(tprint("portable-tests/autorun build/%", CHILD_FILE));
        Launcher.launch_program(child, string.["--fail"]);
    }

    assert(errors == 2);
    print("ok\n");
}

// Cites: [@alecgoncharow/tinyrenderer-jai, build.jai:493], [@corruptmemory/jai-http, first.jai:211]
//= stdout
//| ok
