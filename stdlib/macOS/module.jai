// Bindings to CoreFoundation and the CoreServices file-system events API on macOS, with a helper to convert
// a `CFStringRef` to a Jai string.

#assert OS == .MACOS, "macOS requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";
