#import "Compiler";
#import "Extensions/Build_Profile";

#run,host {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    if !build_program(.["main.jai"], options) return;

    // Copies the folder to bin/assets. Use `into` to pick a subfolder of the output.
    copy_next_to_output(options, "assets");
}
