#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Set to stop the Gradle build procedures from printing what they run.
__no_gradle_build_be_verbose := false;

// Runs the Gradle task `task` in `project_path` and returns `true` when it exits with status 0.
//
// Uses the project's `gradlew` script when it exists, else `gradle` from the `PATH`, always with
// `--no-daemon`. Returns `false` when `task` is empty, `project_path` is not a folder, or the run fails or
// times out. `print_output` echoes Gradle's output.
Tc_run_gradle_task :: (project_path: string, task: string, print_output := true) -> bool {
    return android_gradle_task(project_path, task, print_output);
}
