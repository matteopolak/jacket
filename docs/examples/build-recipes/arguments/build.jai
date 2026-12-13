#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    // Words after a lone `-` on the command line.
    arguments := get_build_options().compile_time_command_line;
    greeting := "hello";
    if arguments.count > 0 greeting = arguments[0];

    w := compiler_create_workspace("hello");
    options := get_build_options(w);
    apply_build_profile(*options);
    options.output_executable_name = "hello";
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string(tprint("GREETING :: \"%\";\n", greeting), w);
    wait_for_build(w);
}
