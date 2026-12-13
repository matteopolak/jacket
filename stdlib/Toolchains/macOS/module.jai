// The target triple and SDK a build for macOS hands to clang.
//
// The SDK is found with `xcrun`, so it needs Xcode or its command-line tools.

// The clang target triple for macOS on `cpu`, with the minimum macOS version `major.minor`
// (`arm64-apple-macos11.0`). Empty when `cpu` has no macOS triple.
// Sources: [@focus-editor/focus, modules/Objective_C/generate.jai:107], [@kooparse/miniaudio-jai, generate.jai:25]
get_macos_target_triple :: (cpu: CPU_Tag, major: int, minor: int) -> string {
    if cpu == .ARM64 return tprint("arm64-apple-macos%.%", major, minor);
    if cpu == .X64 return tprint("x86_64-apple-macos%.%", major, minor);

    return "";
}

// The path of the macOS SDK, and whether it was found.
// Sources: [@constantitus/jai_modules, glfw/generate.jai:209], [@kooparse/miniaudio-jai, generate.jai:118]
get_macos_sdk_path :: () -> path: string, found: bool {
    return apple_sdk_path("macosx");
}

#scope_file
#import "Basic";
#import "internal/apple-sdk";
