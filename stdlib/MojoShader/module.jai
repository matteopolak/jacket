// Bindings to MojoShader, a library that translates Direct3D shaders for other graphics APIs.
//
// `MOJOSHADER_parse` converts compiled shader bytecode for an output profile named by a string, and
// `MOJOSHADER_compileEffect` reads a compiled effect file. The library has no HLSL compiler, shader assembler or
// preprocessor: compile shaders to bytecode first.

// The records follow the width of a pointer, so each system loads the declarations read for its CPUs: one file for every Linux
// CPU, one for WebAssembly's two memory widths, and `declarations.jai` for the rest.
#if OS == .LINUX {
    #load "declarations/linux.jai";
} else #if OS == .WASM {
    #load "declarations/wasm.jai";
} else {
    #load "declarations.jai";
}
