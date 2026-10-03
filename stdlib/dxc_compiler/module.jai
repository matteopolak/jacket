// Bindings to the DirectX Shader Compiler.
//
// [DXC_Compile] compiles HLSL source described by a `Dxc_Shader_Compiler_Args`.

#module_parameters(
    // Nintendo platform support; no declaration depends on it yet.
    NINTENDO_SUPPORT := false
)();

#assert OS == .WINDOWS, "dxc_compiler requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";
