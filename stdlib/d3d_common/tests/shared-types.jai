// test: only(.WINDOWS) check_only
// `d3d11`, `d3d12` and `d3d_compiler` share the `d3dcommon.h` types: a `D3D_FEATURE_LEVEL` from `d3d_common` passes
// to a procedure of each of them. `D3DCompile` takes the blobs `d3d_common` declares, and
// `D3DCreateFunctionLinkingGraph` the interface `d3d11_shader` declares.
D3D11 :: #import "d3d11";
D3D12 :: #import "d3d12";
Compiler :: #import "d3d_compiler";
Common :: #import "d3d_common";
Shader :: #import "d3d11_shader";
W :: #import "Windows";

create_both :: (level: Common.D3D_FEATURE_LEVEL, device11: **D3D11.ID3D11Device, context11: **D3D11.ID3D11DeviceContext, iid: W.IID, device12: **void) {
    chosen: Common.D3D_FEATURE_LEVEL;

    D3D11.D3D11CreateDevice(null, .HARDWARE, null, 0, *level, 1, D3D11.D3D11_SDK_VERSION, device11, *chosen, context11);
    D3D12.D3D12CreateDevice(null, level, iid, device12);
}

compile_shader :: (source: *void, size: u64, blob: **Common.ID3DBlob, errors: **Common.ID3DBlob) {
    Compiler.D3DCompile(source, size, null, null, null, "main", "ps_5_0", 0, 0, blob, errors);
}

link_graph :: (graph: **Shader.ID3D11FunctionLinkingGraph) {
    Compiler.D3DCreateFunctionLinkingGraph(0, graph);
}

reflect :: (reflection: *Shader.ID3D11ShaderReflection, desc: *Shader.D3D11_SHADER_DESC) {
    Shader.ID3D11ShaderReflection_GetDesc(reflection, desc);
}

same_type :: (level: D3D11.D3D_FEATURE_LEVEL) -> D3D12.D3D_FEATURE_LEVEL {
    return level;
}

same_desc :: (desc: Compiler.D3D12_SHADER_DESC) -> D3D12.D3D12_SHADER_DESC {
    return desc;
}

main :: () {}

// Ours: Direct3D binding shared helpers of Jacket
//= exit 0
