#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_module
// Runs `task` through the project's wrapper script, or `gradle` when there is none. Returns `true` on a clean exit.
run_gradle_in :: (project_path: string, task: string, print_output: bool) -> bool {
    if task.count == 0 return false;

    directory, valid := GFiles.is_directory(project_path);
    if !valid || !directory return false;

    #if OS == .WINDOWS wrapper_name := "gradlew.bat";
    else wrapper_name := "gradlew";
    wrapper_path := GText.path_join(project_path, wrapper_name);

    defer free(wrapper_path);
    arguments: [..] string;

    defer array_free(arguments);

    if GFiles.file_exists(wrapper_path) {
        #if OS == .WINDOWS {
            array_add(*arguments, "cmd.exe");
            array_add(*arguments, "/c");
            array_add(*arguments, "gradlew.bat");
        } else {
            array_add(*arguments, "/bin/sh");
            array_add(*arguments, "gradlew");
        }
    } else array_add(*arguments, "gradle");

    array_add(*arguments, task);
    array_add(*arguments, "--no-daemon");
    result, output, errors, timed_out := GProc.run_command(..arguments,
        working_directory = project_path, capture_and_return_output = true, print_captured_output = print_output);

    defer free(output);
    defer free(errors);

    return result.type == .EXITED && result.exit_code == 0 && !timed_out;
}

GFiles :: #import "File_Utilities";

GText :: #import "String";

GProc :: #import "Process";
