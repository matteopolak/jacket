#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    // `--release` or `--profile NAME` arrive here; the lines after this one win.
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    build_program(.["main.jai"], options);
}
