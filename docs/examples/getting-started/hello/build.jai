// The build metaprogram: `jacket build` compiles this file, and its #run builds the program.
#import "Compiler";

build :: () {
    // This workspace only runs the build; the program gets one of its own.
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("hello");
    options := get_build_options(w);
    options.output_executable_name = "hello";
    set_build_options(options, w);

    add_build_file("main.jai", w);
}

#run build();
