// The build metaprogram: `jacket build` compiles this file, and its #run builds the program.
#import "Compiler";
#import "Extensions/Build_Profile";

build :: () {
    // This workspace only runs the build; the program gets one of its own.
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("hello");
    options := get_build_options(w);
    // The settings of `--release` or `--profile NAME`, and the project's output folder.
    apply_build_profile(*options);
    options.output_executable_name = "hello";
    set_build_options(options, w);

    add_build_file("main.jai", w);
}

#run build();
