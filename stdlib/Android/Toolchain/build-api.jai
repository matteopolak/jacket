// Builds an APK for `config` with the backend chosen by `options.mode`.
//
// Returns `true` and the path of the APK on success, or `false` and an empty string on failure; the caller
// frees the path. The mode `.GRADLE` calls [android_generate_apk_gradle], `.COMMAND_LINE_TOOLS` calls
// [android_generate_apk_command_line_tools] and the last mode calls [android_generate_apk_handmade].
// Sources: [@code-72, build.jai:335], [@code-238, build.jai:539]
android_generate_apk :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    if options.mode == .GRADLE return android_generate_apk_gradle(options, config);
    if options.mode == .COMMAND_LINE_TOOLS return android_generate_apk_command_line_tools(options, config);
    if options.mode == .ILL_WRITE_IT_AND_WELL_DO_IT_LIVE_FUCKING_THING_SUCKS return android_generate_apk_handmade(options, config);
    return false, "";
}

// Builds an APK by running Gradle in `config.project_path`.
//
// Copies `options.shared_library_path` and `options.assets_path` into the project first, then runs
// `assembleDebug` or `assembleRelease` (by `options.build_type`). Only
// `app/build/outputs/apk/debug/app-debug.apk` or `app/build/outputs/apk/release/app-release.apk` is looked at.
// When `options.output_path` is set the file is copied there as `options.output_apk_name` (`.apk` added if
// missing, no folder part allowed) and that path is returned; otherwise the path inside the project is
// returned. Returns `false` and an empty string on any failure, including a missing APK.
android_generate_apk_gradle :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    return android_build_gradle(options, config);
}

// Builds an APK with the SDK's `aapt2`, `zipalign` and `apksigner` instead of Gradle.
//
// Uses `options.sdk_path`, or the SDK found by the environment when it is empty, and the newest installed
// build-tools. Generates the Gradle project when it has no manifest. Links resources, packs the library and
// assets, aligns the file and signs it with `apksigner`, then runs `apksigner verify`. Intermediate files go
// under `options.intermediate_path`. The key comes from `options.signing_key_source`: `.CUSTOM` uses
// `options.custom_signing_key`; `.SDK_DEFAULT_DEBUG` uses `~/.android/debug.keystore` (or `debug.keystore` in
// the SDK) with alias `androiddebugkey` and password `android`; `.AUTO_GENERATE` creates
// `generated-signing-key.jks` with `keytool` on first use, with a fixed alias and password. Keystore
// passwords reach `keytool` and `apksigner` through the environment variable `JACKET_ANDROID_KEYSTORE_PASSWORD`,
// never their command lines. Returns `false` and an empty string when a tool is missing or
// fails.
android_generate_apk_command_line_tools :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    return android_build_command_line(options, config);
}

// Builds an APK without the SDK's build tools, and signs it with this module's own APK v2 signer.
//
// Writes the binary manifest from `config`, packs it with `options.shared_library_path` and `options.assets_path`
// into `handmade-unsigned.apk` under `options.intermediate_path`, signs that into `handmade-signed.apk` with
// [apk_sign] or [apk_sign2], and checks the result with [apk_verify]. The key comes from
// `options.signing_key_source` as in [android_generate_apk_command_line_tools], except that `.AUTO_GENERATE`
// makes `generated-signing-key.certificate.der` and `generated-signing-key.private-key.der` with `openssl` on
// first use, unless `options.use_jks_keystore_in_handmade_mode` asks for the same `keytool` keystore as the
// command-line mode. The signer takes ECDSA keys only, and a JKS store must hold exactly one key. Signing loads
// OpenSSL 3's libcrypto at run time; when it is missing this logs an install hint and fails. Returns `true`
// and the APK's path as [android_generate_apk_gradle] does, or `false` and an empty string on any failure.
android_generate_apk_handmade :: (options: Android_Build_Options, config: Android_Project_Config) -> bool, string {
    return android_build_handmade(options, config);
}

#load "../../internal/android-toolchain/android-build.jai";
