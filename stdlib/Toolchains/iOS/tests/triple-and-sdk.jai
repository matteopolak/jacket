// test: skip_on(.WASM, reason = "runs xcrun as a child process, which has no wasm target")
#import "Basic";
#import "String";
#import "Toolchains/iOS";

main :: () {
    assert(get_ios_target_triple() == "arm64-apple-ios");
    assert(get_ios_target_triple(simulator = true) == "arm64-apple-ios-simulator");
    assert(get_ios_target_triple(.X64, simulator = true) == "x86_64-apple-ios-simulator");
    assert(get_ios_target_triple(cpu = .X64) == "x86_64-apple-ios");

    if OS == .MACOS {
        simulator: string = get_ios_sdk_path(simulator = true);
        if simulator assert(contains(simulator, "iPhoneSimulator"));
    }

    print("ok\n");
}

//= stdout
//| ok
