#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";

    // `-L/opt/zlib/lib` would add a folder to search for the library.
    add_linker_arguments(*options, "-lz");

    build_program(.["main.jai"], options);
}
