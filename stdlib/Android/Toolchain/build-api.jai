// Builds an APK for `config` with the backend chosen by `options.mode`.
//
// Returns `true` and the path of the APK on success, or `false` and an empty string on failure; the caller
// frees the path. The mode `.GRADLE` builds with Gradle, `.COMMAND_LINE_TOOLS` with the SDK's command-line tools and
// the last mode packs and signs the APK in this program with APK signature scheme v2.
//
// Keystore passwords never go on a command line, where other users of the machine can read them. The tools are
// started with the password in the `JACKET_ANDROID_KEYSTORE_PASSWORD` environment variable (`keytool -storepass:env`,
// `apksigner --ks-pass env:`), which is removed again afterwards. The environment is shared by all threads, so
// two signing tools started at once with different passwords race.
//
// Only the in-program signer needs OpenSSL 3's libcrypto, which it opens the first time a key is parsed:
// `libcrypto.3.dylib` on macOS (searched through `DYLD_FALLBACK_LIBRARY_PATH`), `libcrypto.so.3` on Linux and
// `libcrypto-3-x64.dll` (`-arm64` on ARM) on Windows. When it is missing, signing logs the library name and an
// install hint and fails.
// Sources: [@creikey/fastcord, build.jai:335], [@lalishansh/gpu-rhi, build.jai:539]
android_generate_apk :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    if options.mode == .GRADLE return assemble_with_gradle(options, config);
    if options.mode == .COMMAND_LINE_TOOLS return assemble_with_command_line_tools(options, config);
    if options.mode == .ILL_WRITE_IT_AND_WELL_DO_IT_LIVE_FUCKING_THING_SUCKS return assemble_by_hand(options, config);
    return false, "";
}

#scope_file
#import "internal/android-toolchain";
