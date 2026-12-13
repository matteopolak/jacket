// Bindings to `d3d11shader.h`, the shader reflection types that `d3d11` and `d3d_compiler` share.
//
// `D3D11_SHADER_DESC` from `ID3D11ShaderReflection_GetDesc` passes between those modules, as they use this module's.

#assert OS == .WINDOWS, "d3d11_shader requires its documented native platform";

#load "declarations.jai";
