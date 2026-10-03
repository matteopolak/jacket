// Bindings to the Direct3D HLSL compiler.
//
// [D3DCompile] compiles shader source held in a string, [D3DCompileFromFile] compiles a file, and
// `D3DReflect` inspects compiled bytecode.

#assert OS == .WINDOWS, "d3d_compiler requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";
