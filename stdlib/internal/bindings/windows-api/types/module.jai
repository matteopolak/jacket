// The base types, constants and records the other parts build on: `windef.h`, `winnt.h` and what has no header of its own, with the thread context of the CPU.
// One of the parts of the Windows declarations (docs/maintainers/tools/native-bindings.md); `Windows` imports them all.
#assert OS == .WINDOWS, "These bindings require their native platform";

#load "declarations/windows.jai";
#load "extras.jai";
#load "names.jai";
