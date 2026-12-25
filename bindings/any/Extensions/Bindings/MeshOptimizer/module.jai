// meshoptimizer 1.3.1-67a14bf4, written by jacket from its recipe. Do not edit.

#if OS == .WASM {
    #load "declarations/wasm.jai";
} else #if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else {
    #load "declarations.jai";
}
