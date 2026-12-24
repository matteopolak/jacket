// Run by tools/bindings/recipe_tests.py for each tested version of the `spirv-cross` recipe.

#import "Basic";
#import "String";
#import "Extensions/Bindings/SPIRV_Cross";

main :: () {
    // A module of one empty compute shader: `#version 450` with a local size of 8 by 4 by 1.
    words := u32.[
        0x07230203, 0x00010000, 0, 5, 0,
        0x00020011, 1, // OpCapability Shader
        0x0003000e, 0, 1, // OpMemoryModel Logical GLSL450
        0x0005000f, 5, 3, 0x6e69616d, 0, // OpEntryPoint GLCompute %3 "main"
        0x00060010, 3, 17, 8, 4, 1, // OpExecutionMode %3 LocalSize 8 4 1
        0x00020013, 1, // %1 = OpTypeVoid
        0x00030021, 2, 1, // %2 = OpTypeFunction %1
        0x00050036, 1, 3, 0, 2, // %3 = OpFunction %1 None %2
        0x000200f8, 4, // OpLabel
        0x000100fd, // OpReturn
        0x00010038, // OpFunctionEnd
    ];

    context_: spvc_context;

    assert(spvc_context_create(*context_) == .SPVC_SUCCESS);
    defer spvc_context_destroy(context_);

    ir: spvc_parsed_ir;

    assert(spvc_context_parse_spirv(context_, words.data, xx words.count, *ir) == .SPVC_SUCCESS);

    cross_compile :: (context_: spvc_context, ir: spvc_parsed_ir, backend: spvc_backend) -> string {
        compiler: spvc_compiler;

        assert(spvc_context_create_compiler(context_, backend, ir, .SPVC_CAPTURE_MODE_COPY, *compiler) == .SPVC_SUCCESS);
        assert(spvc_compiler_get_execution_mode_argument_by_index(compiler, .SpvExecutionModeLocalSize, 0) == 8);

        source: *u8;

        assert(spvc_compiler_compile(compiler, *source) == .SPVC_SUCCESS);

        return to_string(source);
    }

    glsl := cross_compile(context_, ir, .SPVC_BACKEND_GLSL);

    assert(contains(glsl, "layout(local_size_x = 8, local_size_y = 4, local_size_z = 1) in;"));
    assert(contains(glsl, "void main()"));

    hlsl := cross_compile(context_, ir, .SPVC_BACKEND_HLSL);

    assert(contains(hlsl, "numthreads(8, 4, 1)"));

    msl := cross_compile(context_, ir, .SPVC_BACKEND_MSL);

    assert(contains(msl, "kernel void main0()"));

    major, minor, patch: u32;

    spvc_get_version(*major, *minor, *patch);
    assert(major == SPVC_C_API_VERSION_MAJOR && minor == SPVC_C_API_VERSION_MINOR);
    print("ok\n");
}
