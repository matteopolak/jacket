// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// The module's build and loader procedures are part of it: `android_generate_apk` takes build options.
// A Gradle-mode build does not link libcrypto: the handmade signer loads it at run time, and this test builds and
// runs with no libcrypto provided.
#import "Basic";
AT :: #import "Android/Toolchain";

main :: () {
    options: AT.Android_Build_Options;
    config: AT.Android_Project_Config;

    assert(options.mode == .GRADLE && options.signing_key_source == .AUTO_GENERATE);

    // Compiled, not run: each would start Gradle, the SDK's tools or the NDK.
    if get_command_line_arguments().count > 99 {
        AT.android_generate_apk(options, config);
        AT.android_generate_apk_command_line_tools(options, config);
        AT.android_build_and_install_loader_app(config, .{}, options);
    }

    print("ok\n");
}
