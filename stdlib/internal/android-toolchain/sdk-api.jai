#scope_file
#import "Android/Toolchain";
#import "Basic";
#import "Compiler";
#scope_export

// Holds the folders of an NDK install; all three are empty when none was found.
Tc_NDK_Paths :: struct {
    root: string;
    toolchain: string;
    sysroot: string;
}
