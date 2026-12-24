// test: only(.WINDOWS)
// The shader component mapping helpers of d3d12.h are procedures, and the default mapping is the constant the header
// gives: the encoding of the identity swizzle.
#import "Basic";
D3D12 :: #import "d3d12";

main :: () {
    assert(D3D12.D3D12_ENCODE_SHADER_4_COMPONENT_MAPPING(0, 1, 2, 3) == D3D12.D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING);

    mapping := D3D12.D3D12_ENCODE_SHADER_4_COMPONENT_MAPPING(2, 4, 5, 0);

    assert(D3D12.D3D12_DECODE_SHADER_4_COMPONENT_MAPPING(0, mapping) == .FROM_MEMORY_COMPONENT_2);
    assert(D3D12.D3D12_DECODE_SHADER_4_COMPONENT_MAPPING(1, mapping) == .FORCE_VALUE_0);
    assert(D3D12.D3D12_DECODE_SHADER_4_COMPONENT_MAPPING(2, mapping) == .FORCE_VALUE_1);
    assert(D3D12.D3D12_DECODE_SHADER_4_COMPONENT_MAPPING(3, mapping) == .FROM_MEMORY_COMPONENT_0);

    filter := D3D12.D3D12_ENCODE_BASIC_FILTER(1, 0, 1, 0);

    assert(D3D12.D3D12_DECODE_MIN_FILTER(cast(s32) filter) == .LINEAR);
    assert(D3D12.D3D12_DECODE_MAG_FILTER(cast(s32) filter) == .POINT);
    assert(D3D12.D3D12_DECODE_MIP_FILTER(cast(s32) filter) == .LINEAR);

    // The anisotropic filter is linear in all three, and a comparison filter has the comparison reduction.
    anisotropic := D3D12.D3D12_ENCODE_ANISOTROPIC_FILTER(0);

    assert(D3D12.D3D12_DECODE_IS_ANISOTROPIC_FILTER(cast(s32) anisotropic));
    assert(!D3D12.D3D12_DECODE_IS_ANISOTROPIC_FILTER(cast(s32) filter));
    assert(!D3D12.D3D12_DECODE_IS_COMPARISON_FILTER(cast(s32) anisotropic));
    assert(D3D12.D3D12_DECODE_IS_COMPARISON_FILTER(cast(s32) D3D12.D3D12_ENCODE_BASIC_FILTER(1, 1, 1, 1)));
    print("ok\n");
}

// Ours: Direct3D binding generated from the headers
//= stdout
//| ok
