#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("hello");
    options := get_build_options(w);
    apply_build_profile(*options);
    options.output_executable_name = "hello";
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    // Source text added to the program, as if it were written in main.jai.
    builder: String_Builder;
    append(*builder, "SQUARES :: int.[");
    for 1..6 print(*builder, "%, ", it * it);
    append(*builder, "];\n");
    print(*builder, "GREETING :: \"%\";\n", "hello from build.jai");
    add_build_string(builder_to_string(*builder,, temp), w);

    wait_for_build(w);
}
