#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    // A Linux program for 64-bit ARM, built from any host.
    options.os_target = .LINUX;
    options.cpu_target = .ARM64;

    build_program(.["main.jai"], options);
}
