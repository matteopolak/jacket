#if OS == .IOS {
    // Returns the compiler target triple for iOS on `cpu`.
    get_ios_target_triple :: (cpu: CPU_Tag) -> string {
        return Toolchain.target_triple(cpu);
    }

    // Returns the path of the iPhone OS SDK, as `xcrun --sdk iphoneos --show-sdk-path` reports it.
    //
    // Returns an empty string after printing a message to standard error when `xcrun` fails. The first
    // successful answer is kept, and the module owns the string.
    get_ios_sdk_path :: () -> string {
        return Toolchain.ios_sdk_path();
    }

    // Returns the path of the iPhone Simulator SDK, as `xcrun --sdk iphonesimulator --show-sdk-path`
    // reports it.
    //
    // Failure and ownership are as for [get_ios_sdk_path].
    get_ios_simulator_sdk_path :: () -> string {
        return Toolchain.simulator_sdk_path();
    }
}

#scope_file
#if OS == .IOS Toolchain :: #import "internal/bindings/apple-toolchain";
