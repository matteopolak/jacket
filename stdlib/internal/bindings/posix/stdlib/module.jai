// `stdlib.h`: the environment, temporary files, path resolution, number parsing, sorting and searching.
// One of the parts of the POSIX declarations (docs/maintainers/tools/native-bindings.md); `POSIX` imports them all.
#assert OS == .LINUX || OS == .MACOS || OS == .ANDROID || OS == .IOS, "These bindings require their native platform";

#if OS == .LINUX {
    #load "declarations/linux.jai";
}

#if OS == .ANDROID {
    #load "declarations/android.jai";
}

#if OS == .MACOS {
    #load "declarations/macos.jai";
}

#if OS == .IOS {
    #load "declarations/ios.jai";
}
