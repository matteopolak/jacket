// `shellapi.h`: `ShellExecute`, `CommandLineToArgvW` and the notification icon.
// One of the parts of the Windows declarations (docs/maintainers/tools/native-bindings.md); `Windows` imports them all.
#assert OS == .WINDOWS, "These bindings require their native platform";

#load "declarations/windows.jai";
