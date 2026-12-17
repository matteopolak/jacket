// Network resources and the socket records the other parts name.
// One of the parts of the Windows declarations (docs/maintainers/tools/native-bindings.md); `Windows` imports them all.
#assert OS == .WINDOWS, "These bindings require their native platform";

#load "declarations/windows.jai";
