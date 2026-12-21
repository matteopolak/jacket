// Bindings to meshoptimizer, a library that prepares triangle meshes for rendering.
//
// `meshopt_generateVertexRemap` merges duplicate vertices, `meshopt_optimizeVertexCache` reorders indices,
// `meshopt_simplify` reduces the triangle count, and `meshopt_encodeVertexBuffer` compresses vertex data.

// The records follow the width of a pointer, so each system loads the declarations read for its CPUs: one file for every Linux
// CPU, one for WebAssembly's two memory widths, and `declarations.jai` for the rest.
#if OS == .LINUX {
    #load "declarations/linux.jai";
} else #if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations.jai";
}
