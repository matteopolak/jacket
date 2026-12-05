#scope_module

android_gradle_apk :: (project_path: string, release: bool) -> bool, string {
    if !Tc_run_gradle_task(project_path, ifx release then "assembleRelease" else "assembleDebug") return false, "";

    path := Gradle_String.path_join(project_path, ifx release then "app/build/outputs/apk/release/app-release.apk" else "app/build/outputs/apk/debug/app-debug.apk");
    if !Gradle_File.file_exists(path) {
        free(path);
        return false, "";
    }

    return true, path;
}

#scope_file

Gradle_File :: #import "File_Utilities";
Gradle_String :: #import "String";

#scope_file
#import "internal/android-toolchain";
