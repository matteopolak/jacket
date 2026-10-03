#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Folders of an NDK install: all three are empty when no NDK was found.
Ndk_Directories :: struct {
    root: string;
    toolchain: string;
    sysroot: string;
}
