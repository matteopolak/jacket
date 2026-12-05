#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Set to silence the commands the Gradle and SDK-tool build procedures would print.
__no_gradle_build_be_verbose := false;

// Runs Gradle task `task` in `project_path`; returns `true` when it exits with status 0.
//
// Runs the project's `gradlew` script if present, otherwise `gradle` from the `PATH`, always with
// `--no-daemon`. Returns `false` for an empty `task`, a `project_path` that is not a folder, or a failed or
// timed-out run. `print_output` echoes Gradle's output.
Tc_run_gradle_task :: (project_path: string, task: string, print_output := true) -> bool {
    return run_gradle_in(project_path, task, print_output);
}
