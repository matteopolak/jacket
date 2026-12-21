// The folders of the user and the memory the shell gives back: `SHGetKnownFolderPath`, `GetUserProfileDirectoryW` and `CoTaskMemFree`.
// One of the parts of the Windows declarations (docs/maintainers/tools/native-bindings.md); `Windows` imports them all.
#assert OS == .WINDOWS, "These bindings require their native platform";

#load "declarations/windows.jai";
