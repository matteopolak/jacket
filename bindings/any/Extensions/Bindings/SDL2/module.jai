// sdl2 2.32.10, written by jacket from its recipe. Do not edit.

#if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else #if OS == .MACOS {
    #load "declarations/macos.jai";
} else {
    #load "declarations.jai";
}
