// Windows, messages, input, dialogs, menus, the shell and its COM interfaces, common controls and printing.
// One of the parts of the Windows declarations (docs/maintainers/tools/native-bindings.md); `Windows` imports them all.
#assert OS == .WINDOWS, "These bindings require their native platform";

#load "declarations/windows.jai";
#load "extras.jai";
