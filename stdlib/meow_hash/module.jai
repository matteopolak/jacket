// Meow hash, a fast 128-bit non-cryptographic hash built on AES instructions.
//
// [MeowHash] hashes a buffer in one call; [meow_state] with [MeowBegin], [MeowAbsorb] and [MeowEnd] takes it
// in pieces. The result lives in a vector register: read it with [MeowU64From]. Only x64
// CPUs with AES-NI have it.

#load "data.jai";
#load "registers.jai";
#load "finalize.jai";
#load "stream.jai";

#scope_module
Lanes :: #import "internal/hash/meow-lanes";
