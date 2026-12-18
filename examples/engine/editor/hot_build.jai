// Builds one folder of a project as a hot-reload library:
//
//   jaic hot_build.jai - <project> <folder> <library>
//
// `folder` is "scripts" (game code) or "editor" (editor plugins); `library` is the file to write (give each build a new name). The editor runs this
// itself when a file in the folder changes (see hot.jai); errors are reported as usual, by file and line.

#import "Basic";
#import "Compiler";
#import,dir "../modules/Script_Build";

#run {
    set_build_options_dc(.{ do_output = false }); // this file only drives the build

    args := get_build_options().compile_time_command_line;

    if args.count < 3 {
        print("usage: jaic hot_build.jai - <project> <folder> <library>\n");
        exit(1);
    }

    // The editor folder holds plugins: they are compiled with the root that joins them to the editor. Scripts get a
    // root that loads the editor's modules too, so both sides lay `#Context` out alike.
    plugins := args[1] == "editor";
    root := tprint("%/%", #filepath, ifx plugins then "plugin_root.jai" else "script_root.jai");

    if !build_hot_library(.{ root = root, project = args[0], folder = args[1], output = args[2], plugins = plugins }) exit(1);
}
