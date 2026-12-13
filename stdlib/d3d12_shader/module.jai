// Bindings to `d3d12shader.h`, the shader reflection types that `d3d12` and `d3d_compiler` share.
//
// `D3D12_SHADER_DESC` from `ID3D12ShaderReflection_GetDesc` passes between those modules, as they use this module's.

#assert OS == .WINDOWS, "d3d12_shader requires its documented native platform";

#load "declarations.jai";
