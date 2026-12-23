// Run by tools/bindings/recipe_tests.py for each tested version of the `spirv-reflect` recipe.

#import "Basic";
#import "Extensions/Bindings/SPIRV_Reflect";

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

    shader: SpvReflectShaderModule;
    result := spvReflectCreateShaderModule(cast(u64) (words.count * size_of(u32)), words.data, *shader);

    assert(result == .SPV_REFLECT_RESULT_SUCCESS);
    defer spvReflectDestroyShaderModule(*shader);

    assert(to_string(shader.entry_point_name) == "main");
    assert(shader.entry_points[0].local_size.x == 8);

    print("ok\n");
}
