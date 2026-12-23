#import "Compiler";
#import "Extensions/Build_Profile";

// The module exports nothing on other systems.
#if OS == .WINDOWS #import "Windows_Resources";

#run,host {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    if !build_program(.["main.jai"], options) return;

    #if OS == .WINDOWS {
        if options.os_target == .WINDOWS set_icon_by_filename(output_file(options), "app.ico");
    }
}
