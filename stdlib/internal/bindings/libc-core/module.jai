// The C library calls of `internal/libc`, as the headers of each system declare them. To bind another, add it to the
// `only` lists of the `Libc_*` modules in tools/bindings/generator/generate.jai and regenerate.
#if OS == .MACOS {
    #load "declarations/macos.jai";
} else #if OS == .IOS {
    #load "declarations/ios.jai";
} else #if OS == .ANDROID {
    #load "declarations/android.jai";
    #load "declarations/android-log.jai";
} else #if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else #if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations/linux.jai";
}
