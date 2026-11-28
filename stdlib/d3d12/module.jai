// Bindings to Direct3D 12. `D3D12CreateDevice` creates a device; the interfaces are COM structs.
//
// Turn on `INCLUDE_DEBUG_BINDINGS` to add the debug-layer interfaces.

#module_parameters(
    // Includes the debug-layer interfaces.
    INCLUDE_DEBUG_BINDINGS := false
)();

#assert OS == .WINDOWS, "d3d12 requires its documented native platform";

#load "declarations.jai";
