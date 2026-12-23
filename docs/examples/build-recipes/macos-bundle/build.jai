#import "Compiler";
#import "Extensions/Build_Profile";
#import "MacOS_Bundler";

#run,host {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    if !build_program(.["main.jai"], options) return;

    // The bundle procedures run macOS tools, so they are guarded.
    #if OS == .MACOS {
        if options.os_target == .MACOS {
            plist_start("com.example.hello", "hello", "1.0.0");
            plist_write_key_value("LSMinimumSystemVersion", "13.0");
            plist_end();

            bundle := create_app_bundle("bin/Hello", output_file(options));
            codesign(bundle, "-"); // "-" signs ad hoc; name a Developer ID to distribute
            create_dmg("Hello", bundle); // writes Hello.dmg in the project folder
        }
    }
}
