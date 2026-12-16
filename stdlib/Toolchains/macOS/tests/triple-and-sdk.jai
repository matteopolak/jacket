// test: skip_on(.WASM, reason = "runs xcrun as a child process, which has no wasm target")
#import "Basic";
#import "Toolchains/macOS";

main :: () {
    assert(get_macos_target_triple(.ARM64, 11, 0) == "arm64-apple-macos11.0");

    major: s32 = 10;
    minor: s32 = 15;

    assert(get_macos_target_triple(.X64, major, minor) == "x86_64-apple-macos10.15");

    if OS == .MACOS {
        sdk, found := get_macos_sdk_path();
        assert(found && sdk.count > 0);
    }

    print("ok\n");
}

//= stdout
//| ok
