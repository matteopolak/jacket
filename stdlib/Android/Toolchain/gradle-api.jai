// Builds the project at `project_path` with Gradle and returns `true` and the APK path.
//
// Deprecated; pass an [Android_Build_Options] and an [Android_Project_Config] instead. Runs `assembleRelease`
// when `release` is set, else `assembleDebug`. Returns `false` and an empty string when Gradle fails or the
// APK is missing; the caller frees the path.
// Sources: [@creikey/fastcord, build.jai:335], [@lalishansh/gpu-rhi, build.jai:539]
android_generate_apk :: (project_path: string, release := false) -> bool, string #deprecated "Pass an Android_Build_Options as the first argument instead." {
    return android_gradle_apk(project_path, release);
}

#load "android-gradle.jai";
