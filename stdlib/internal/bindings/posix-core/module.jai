// The part of the POSIX declarations that the library's always-loaded code names (time, errno, files, memory maps,
// threads), so a program that needs no more parses no more. `internal/bindings/posix-api` adds the rest.
#assert OS == .LINUX || OS == .MACOS || OS == .ANDROID || OS == .IOS, "These bindings require their native platform";

#load "../../../POSIX/declarations.jai";
#load "../../../POSIX/wrappers.jai";
