// Bindings to DXGI, the Windows graphics infrastructure for adapters, outputs and swap chains.
//
// `CreateDXGIFactory1` creates the factory that the other interfaces come from.

#assert OS == .WINDOWS, "dxgi requires its documented native platform";

#load "declarations.jai";
