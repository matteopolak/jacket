// The shader stage [DXC_Compile] compiles for.
// Sources: [@fda0/treasure, src/baker/baker_main.jai:116]
Shader_Type :: enum {
    Vertex;
    Fragment;
    Compute;
    Hull;
    Domain;
    Mesh;
    Amplification;
    Library;
}

// What [DXC_Compile] compiles and how: the HLSL source, its entry point and shader model, the stage, and the
// compiler options. `spirv_target_env` selects SPIR-V output, and `turn_off_validation` skips DXIL validation.
// Sources: [@fda0/treasure, src/baker/baker_main.jai:116]
Dxc_Shader_Compiler_Args :: struct {
    shader_name: string;
    shader_source: string;
    shader_model_version: string;
    shader_type: Shader_Type;
    entry_point: string;
    defines: [] string;
    extra_args: [] string;
    add_debug_info: bool;
    warnings_as_error: bool;
    skip_optimization: bool;
    spirv_target_env: string;
    spirv_generate_non_semanantic_debug_info := true;
    turn_off_validation: bool;
}

// Compiles `args.shader_source` to a shader binary and returns its bytes.
//
// The shader stage comes from `args.shader_type`. On failure it prints a `DXC:` message to standard output,
// writes the compiler's diagnostics to standard error and returns an empty array. The caller frees the
// result.
// Sources: [@fda0/treasure, src/baker/baker_main.jai:140]
DXC_Compile :: (args: Dxc_Shader_Compiler_Args) -> [..] u8 {
    return NativeCompile.compile(args);
}

#scope_file
NativeCompile :: #import "internal/bindings/dxc-compile";
