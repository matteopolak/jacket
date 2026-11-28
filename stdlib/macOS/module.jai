// Bindings to CoreFoundation and the CoreServices file-system events API on macOS, with helpers to convert
// between Jai strings and `CFStringRef`.
//
// [cfstring_from_string] and [to_string] convert in each direction.

#assert OS == .MACOS, "macOS requires its documented native platform";

#load "declarations.jai";
#load "wrappers.jai";
