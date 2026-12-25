// stb_vorbis 1.25.1-21866938, written by jacket from its recipe. Do not edit.

#if OS == .WASM {
    #load "declarations/wasm.jai";
} else #if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else {
    #load "declarations.jai";
}
