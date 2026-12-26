// harfbuzz 15.2.0, written by jacket from its recipe. Do not edit.

#if OS == .WASM {
    #load "../declarations/wasm.jai";
} else #if OS == .WINDOWS {
    #load "../declarations/windows.jai";
} else {
    #load "../declarations.jai";
}
