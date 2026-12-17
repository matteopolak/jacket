// COM and OLE: interface tables, variants and structured storage.
// One of the parts of the Windows declarations (docs/maintainers/tools/native-bindings.md); `Windows` imports them all.
#assert OS == .WINDOWS, "These bindings require their native platform";

#load "declarations/windows.jai";
#load "extras.jai";
