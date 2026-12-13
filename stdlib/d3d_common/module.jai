// Bindings to `d3dcommon.h`, the Direct3D types that `d3d11`, `d3d12` and `d3d_compiler` share.
//
// `D3D_FEATURE_LEVEL` from one of those modules passes to a procedure of another, as they all use this module's.

#assert OS == .WINDOWS, "d3d_common requires its documented native platform";

#load "declarations.jai";
