// Bindings to Direct3D 11. `D3D11CreateDevice` creates a device and its immediate context; the interfaces
// are COM structs.
//
// Turn on `INCLUDE_DEBUG_BINDINGS` to add the debug-layer interfaces.

#module_parameters(
    // Includes the debug-layer interfaces.
    INCLUDE_DEBUG_BINDINGS := false
)();

#assert OS == .WINDOWS, "d3d11 requires its documented native platform";

#load "declarations.jai";
