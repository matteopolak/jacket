// Builds the editor with a project's scripts and editor plugins compiled in:
//
//   jaic build.jai - <project> [output]
//
// `output` defaults to `<project>/.build/editor`; relative paths are relative to this folder. The
// editor runs this itself when a script changes (see scripts.jai); errors are reported as usual, by
// file and line.

#import "Basic";
#import "Compiler";
#import,dir "../modules/Script_Build";

#run,host {
    set_build_options_dc(.{ do_output = false }); // this file only drives the build

    args := get_build_options().compile_time_command_line;

    if args.count < 1 {
        print("usage: jaic build.jai - <project> [output]\n");
        exit(1);
    }

    project := args[0];
    output := ifx args.count > 1 then args[1] else tprint("%/.build/editor", project);

    if !build_with_scripts(.{ root = tprint("%/scripted_main.jai", #filepath), project = project, output = output, editor_plugins = true }) exit(1);
}
