// Builds an APK for `config` with the backend chosen by `options.mode`.
//
// Returns `true` and the path of the APK on success, or `false` and an empty string on failure; the caller
// frees the path. The mode `.GRADLE` builds with Gradle, `.COMMAND_LINE_TOOLS` with the SDK's command-line tools and
// the last mode packs and signs the APK in this program.
// Sources: [@creikey/fastcord, build.jai:335], [@lalishansh/gpu-rhi, build.jai:539]
android_generate_apk :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    if options.mode == .GRADLE return Tc_android_generate_apk_gradle(options, config);
    if options.mode == .COMMAND_LINE_TOOLS return Tc_android_generate_apk_command_line_tools(options, config);
    if options.mode == .ILL_WRITE_IT_AND_WELL_DO_IT_LIVE_FUCKING_THING_SUCKS return Tc_android_generate_apk_handmade(options, config);
    return false, "";
}

#scope_file
#import "internal/android-toolchain";
