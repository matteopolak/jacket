// The target triple and SDK a build for iOS, or its simulator, hands to clang.
//
// The SDKs are found with `xcrun`, so they need Xcode with its iOS platforms.

// The clang target triple for iOS on `cpu` (`arm64-apple-ios`), or for its simulator
// (`arm64-apple-ios-simulator`). Empty when `cpu` has no iOS triple.
// Sources: [@constantitus/jai_modules, fadec/generate.jai:159], [@constantitus/jai_modules, ANGLE/generate.jai:132]
get_ios_target_triple :: (cpu := CPU_Tag.ARM64, simulator := false) -> string {
    triple := Target_Triple.default_target_triple(.IOS, cpu);
    if !triple || !simulator return triple;

    return tprint("%-simulator", triple);
}

// The path of the iOS SDK, or of the simulator's SDK. Empty when it was not found.
// Sources: [@constantitus/jai_modules, fadec/generate.jai:158], [@constantitus/jai_modules, dr_wav/generate.jai:87]
get_ios_sdk_path :: (simulator := false) -> string {
    path, _ := apple_sdk_path(ifx simulator then "iphonesimulator" else "iphoneos");
    return path;
}

#scope_file
#import "Basic";
#import "internal/apple-sdk";
Target_Triple :: #import "internal/target-triple";
