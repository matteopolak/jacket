// freetype 2.15.1-d23519ac, written by jacket from its recipe. Do not edit.

#if OS == .WASM {
    #load "declarations/wasm.jai";
} else #if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else {
    #load "declarations.jai";
}
