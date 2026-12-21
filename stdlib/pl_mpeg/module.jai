// Bindings to pl_mpeg, an MPEG-1 video and MP2 audio decoder with an MPEG-PS demuxer.
//
// `plm_create_with_filename` and `plm_create_with_memory` open a program stream; `plm_decode` advances it, and the
// callbacks set with `plm_set_video_decode_callback` and `plm_set_audio_decode_callback` receive each frame and block of
// samples. `plm_video_create_with_buffer` decodes a bare MPEG-1 video stream, one `plm_video_decode` call per frame.

// The records follow the width of a pointer, so each system loads the declarations read for its CPUs: one file for every Linux
// CPU, one for WebAssembly's two memory widths, and `declarations.jai` for the rest.
#if OS == .LINUX {
    #load "declarations/linux.jai";
} else #if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations.jai";
}
