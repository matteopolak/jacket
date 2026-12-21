// Bindings to stb_vorbis, an Ogg Vorbis decoder.
//
// `stb_vorbis_decode_filename` and `stb_vorbis_decode_memory` decode a whole stream to 16-bit samples, and
// `stb_vorbis_open_filename` and `stb_vorbis_open_memory` open a stream to decode it in pieces.

// The records follow the width of a pointer, so each system loads the declarations read for its CPUs: one file for every Linux
// CPU, one for WebAssembly's two memory widths, and `declarations.jai` for the rest.
#if OS == .LINUX {
    #load "declarations/linux.jai";
} else #if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations.jai";
}
