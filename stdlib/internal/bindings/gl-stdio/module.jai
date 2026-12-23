// The C library calls `GL` makes for its messages and version strings, as the headers of each system declare them.
#if OS == .MACOS {
    #load "declarations/macos.jai";
} else #if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else {
    #load "declarations/linux.jai";
}
