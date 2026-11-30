#import "Basic";
#import "Compiler";
#import "String";

build :: () {
    set_build_options_dc(.{ do_output = false });

    // Words after `-` on the command line are the build program's own.
    arguments := get_build_options().compile_time_command_line;
    loud := array_find(arguments, "loud");

    w := compiler_create_workspace("greeter");
    options := get_build_options(w);
    options.output_executable_name = "greeter";
    options.output_path = "bin";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string(tprint("LOUD :: %;\nBUILT_WITH :: \"%\";\n", loud, join(..arguments, " ",, temp)), w);

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;

        if message.kind == .PHASE {
            phase := cast(*Message_Phase) message;
            if phase.phase == .POST_WRITE_EXECUTABLE print("build.jai: wrote %\n", phase.executable_name);
        }
    }

    compiler_end_intercept(w);
}

#run build();
