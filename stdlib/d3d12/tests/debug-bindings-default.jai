// test: only(.WINDOWS)
// Without INCLUDE_DEBUG_BINDINGS the debug-layer interfaces of d3d12sdklayers.h are not declared; the rest of the module is.
#import "Basic";
D3D12 :: #import "d3d12";

#assert !#exists(D3D12.ID3D12Debug), "the debug layer is left out";
#assert !#exists(D3D12.ID3D12InfoQueue), "the info queue is left out";

main :: () {
    assert(size_of(D3D12.ID3D12Device) > 0);
    print("ok\n");
}

// Ours: Direct3D binding generated from the headers
//= stdout
//| ok
