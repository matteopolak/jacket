// test: only(.WINDOWS)
// With INCLUDE_DEBUG_BINDINGS the debug-layer interfaces of d3d12sdklayers.h are declared.
#import "Basic";
D3D12 :: #import "d3d12"()(INCLUDE_DEBUG_BINDINGS = true);

main :: () {
    assert(size_of(D3D12.ID3D12Debug) > 0);
    assert(size_of(D3D12.ID3D12InfoQueue) > 0);
    print("ok\n");
}

// Ours: Direct3D binding generated from the headers
//= stdout
//| ok
