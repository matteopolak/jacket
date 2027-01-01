// Ours: part of the program `build.jai` builds and reads the notes of.
// An application whose serializers and command table `build.jai` writes during the build. The
// serializers are called through `serialize` and the table through `run_command`.
#import "Basic";
#import,dir "modules/Geometry";

#load "shapes.jai";
#load "commands.jai";

#placeholder serialize;
#placeholder run_command;

main :: () {
    arguments := get_command_line_arguments();

    if arguments.count < 2 {
        show_shapes();
        return;
    }

    if !run_command(arguments[1], array_view(arguments, 2, arguments.count - 2)) {
        print("unknown command %\n", arguments[1]);
    }
}
