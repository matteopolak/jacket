// test: skip_on(.WASM, reason = "finds the NDK through the file system and environment, which have no wasm target")
#import "Basic";
#import "String";
#import "Toolchains/Android";

main :: () {
    triple, with_sdk := get_android_target_triple(.ARM64);

    assert(triple == "aarch64-linux-android");
    assert(with_sdk == tprint("aarch64-linux-android%", ANDROID_SDK_LEVEL));

    only_triple := get_android_target_triple(.X64);

    assert(only_triple == "x86_64-linux-android");

    ndk := get_ndk_paths();
    if ndk.root assert(begins_with(ndk.sysroot, ndk.root));

    print("ok\n");
}

//= stdout
//| ok
