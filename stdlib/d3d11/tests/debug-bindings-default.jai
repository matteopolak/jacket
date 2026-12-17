// test: only(.WINDOWS)
// Without INCLUDE_DEBUG_BINDINGS the debug-layer interfaces of d3d11sdklayers.h are not declared; the rest of the module is.
#import "Basic";
D3D11 :: #import "d3d11";

#assert !#exists(D3D11.ID3D11Debug), "the debug layer is left out";
#assert !#exists(D3D11.ID3D11InfoQueue), "the info queue is left out";

main :: () {
    assert(size_of(D3D11.ID3D11Device) > 0);
    print("ok\n");
}

// Ours: Direct3D binding generated from the headers
//= stdout
//| ok
