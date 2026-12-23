#import "Basic";
#import "Compiler";
#import "Process";
#import "Extensions/Build_Profile";

#run,host {
    set_build_options_dc(.{ do_output = false });

    // Run the project's tests first; a failure stops the build.
    started, exit_code, output, errors := os_run_command("jacket", "test", capture_and_return_output = true);
    if !started || exit_code != 0 {
        compiler_report(tprint("tests failed:\n%%", output, errors));
        return;
    }

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";

    build_program(.["main.jai"], options);
}
