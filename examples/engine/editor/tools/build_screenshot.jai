// Builds `screenshot` with a project's scripts and editor plugins:
//
//   jaic build_screenshot.jai - <project>
//
// writes `<project>/.build/screenshot`, which is run from the project folder.

#import "Basic";
#import "Compiler";
#import,dir "../../modules/Script_Build";

#run,host {
    set_build_options_dc(.{ do_output = false }); // this file only drives the build

    args := get_build_options().compile_time_command_line;

    if args.count < 1 {
        print("usage: jaic build_screenshot.jai - <project>\n");
        exit(1);
    }

    project := args[0];
    output := tprint("%/.build/screenshot", project);

    if !build_with_scripts(.{ root = tprint("%/screenshot.jai", #filepath), project = project, output = output, editor_plugins = true }) exit(1);
}
