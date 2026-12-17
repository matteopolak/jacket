// A workspace's `compile_time_command_line` is what its own compile-time code reads back from `get_build_options`.
C :: #import "Compiler";
#import "Basic";

#run,stallable {
    w := C.compiler_create_workspace("command line forwarding");
    options := C.get_build_options(w);
    options.output_type = .NO_OUTPUT;
    options.compile_time_command_line = .["first", "-literal"];
    C.set_build_options(options, w);
    C.compiler_begin_intercept(w);
    C.add_build_string("#import \"Basic\"; C :: #import \"Compiler\"; #run { args := C.get_build_options().compile_time_command_line; assert(args.count == 2 && args[0] == \"first\" && args[1] == \"-literal\"); }", w);

    while true {
        message := C.compiler_wait_for_message();

        assert(message != null);

        if message.kind == .COMPLETE {
            complete := cast(*C.Message_Complete) message;
            assert(complete.error_code == .NONE);
            break;
        }
    }

    C.compiler_end_intercept(w);
}

main :: () {
    print("ok\n");
}

// Cites: [@corruptmemory/jai-wayland, first.jai:295]
//= stdout
//| ok
