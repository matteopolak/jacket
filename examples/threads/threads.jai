// The browser/WASI build runs threads on the cooperative scheduler in cooperative.jai.
// Other targets use the native Thread module.
#if OS == .WASM {
    #load "cooperative.jai";
} else {
    #load "native.jai";
}
