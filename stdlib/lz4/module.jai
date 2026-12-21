// Bindings to LZ4, a fast block compressor.
//
// `LZ4_compressBound` gives the buffer size `LZ4_compress_default` needs, and `LZ4_decompress_safe`
// decompresses a block into a buffer of known capacity.

// The records follow the width of a pointer, so each system loads the declarations read for its CPUs: one file for every Linux
// CPU, one for WebAssembly's two memory widths, and `declarations.jai` for the rest.
#if OS == .LINUX {
    #load "declarations/linux.jai";
} else #if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations.jai";
}
