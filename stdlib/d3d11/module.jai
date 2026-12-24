// Bindings to Direct3D 11. `D3D11CreateDevice` creates a device and its immediate context; the interfaces
// are COM structs.
//
// The debug-layer interfaces of `d3d11sdklayers.h` (`ID3D11Debug`, `ID3D11InfoQueue` and the rest) are left out unless
// the import asks for them: `#import "d3d11"()(INCLUDE_DEBUG_BINDINGS = true)`.

#module_parameters()(
    // Includes the debug-layer interfaces, their enums and constants.
    // Sources: [@gothamor/tokimeki-memorial-english-patch, app/src/gui.jai:35], [@rubenbala/uppies, src/main.jai:35], [@jdswebb/jai-ml, main.jai:6]
    INCLUDE_DEBUG_BINDINGS := false
);

#assert OS == .WINDOWS, "d3d11 requires its documented native platform";

#load "declarations.jai";

#if INCLUDE_DEBUG_BINDINGS #load "declarations-debug.jai";

// The shared modules' names are exported from here too, so importing this module alone names them.
#scope_export
using Common :: #import "d3d_common";
using Shader :: #import "d3d11_shader";
