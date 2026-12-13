// Bindings to the Direct3D HLSL compiler.
//
// [D3DCompile] compiles shader source held in a string, [D3DCompileFromFile] compiles a file, and
// `D3DReflect` inspects compiled bytecode.

#assert OS == .WINDOWS, "d3d_compiler requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";

// The shared modules' names are exported from here too, so importing this module alone names them.
#scope_export
using Common :: #import "d3d_common";
using Shader :: #import "d3d11_shader";
using Shader12 :: #import "d3d12_shader";
