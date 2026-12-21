// Bindings to MojoShader, a library that translates Direct3D shaders for other graphics APIs.
//
// `MOJOSHADER_parse` converts compiled shader bytecode for an output profile named by a string, and
// `MOJOSHADER_compileEffect` reads a compiled effect file. The library has no HLSL compiler, shader assembler or
// preprocessor: compile shaders to bytecode first.

#load "declarations.jai";
