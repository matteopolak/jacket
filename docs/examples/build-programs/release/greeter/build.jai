#import "Basic";
#import "Compiler";
#import "String";
#import "Extensions/Build_Profile";

build :: () {
    set_build_options_dc(.{ do_output = false });

    // Words after `-` on the command line are the build program's own.
    arguments := get_build_options().compile_time_command_line;
    loud := array_find(arguments, "loud");

    w := compiler_create_workspace("greeter");
    options := get_build_options(w);
    // The settings of `--release` or `--profile NAME`. Fields set after this win.
    apply_build_profile(*options);
    options.output_executable_name = "greeter";
    options.output_path = "bin";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string(tprint("LOUD :: %;\nBUILT_WITH :: \"%\";\n", loud, join(..arguments, " ",, temp)), w);

    wait_for_build(w, .{ phase = report_written });
}

report_written :: (message: *Message_Phase, data: *void) {
    if message.phase == .POST_WRITE_EXECUTABLE print("build.jai: wrote %\n", message.executable_name);
}

#run build();
