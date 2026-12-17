// test: only(.WINDOWS)
// INCLUDE_DEBUG_BINDINGS is a program parameter: it is set in the second list of the import.
#import "Basic";
D3D11 :: #import "d3d11"()(INCLUDE_DEBUG_BINDINGS = true);

main :: () {
    assert(size_of(D3D11.ID3D11Debug) > 0);
    print("ok\n");
}

// Ours: Direct3D binding generated from the headers
//= stdout
//| ok
