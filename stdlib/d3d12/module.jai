// Bindings to Direct3D 12. `D3D12CreateDevice` creates a device; the interfaces are COM structs.
//
// The debug-layer interfaces are always included. `#import "d3d12"()(INCLUDE_DEBUG_BINDINGS = true)` is accepted.

#module_parameters()(
    // Accepted so a program written for another binding of this API imports unchanged. The debug-layer interfaces
    // are always present.
    INCLUDE_DEBUG_BINDINGS := false
);

#assert OS == .WINDOWS, "d3d12 requires its documented native platform";

#load "declarations.jai";
