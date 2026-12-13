#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_path = "bin";

    options.output_executable_name = "server";
    if !build_program(.["server/main.jai"], options, name = "server") return;

    options.output_executable_name = "client";
    build_program(.["client/main.jai"], options, name = "client");
}
