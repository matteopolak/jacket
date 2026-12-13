// Bindings to Direct3D 12. `D3D12CreateDevice` creates a device; the interfaces are COM structs.
//
// The debug-layer interfaces of `d3d12sdklayers.h` (`ID3D12Debug`, `ID3D12InfoQueue` and the rest) are left out unless
// the import asks for them: `#import "d3d12"()(INCLUDE_DEBUG_BINDINGS = true)`.

#module_parameters()(
    // Includes the debug-layer interfaces, their enums and constants.
    INCLUDE_DEBUG_BINDINGS := false
);

#assert OS == .WINDOWS, "d3d12 requires its documented native platform";

#load "declarations.jai";

#if INCLUDE_DEBUG_BINDINGS #load "declarations-debug.jai";

// The shared modules' names are exported from here too, so importing this module alone names them.
#scope_export
using Common :: #import "d3d_common";
using Shader :: #import "d3d12_shader";
