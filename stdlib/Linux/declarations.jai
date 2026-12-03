// Not generated from the library's published headers yet: tools/bindings/native/generate.py does not
// cover this module (docs/tools/native-bindings.md).

#scope_file
#import "POSIX";

libc :: #library,system "c"; @native(external)
#scope_export

// Types and layouts

// Aliases and constants

// Native storage

// Native entry points

// Convenience operations

// Each platform's own declarations, parsed only when compiling for it.
#if OS == .LINUX {
    #load "declarations/linux.jai";
}
