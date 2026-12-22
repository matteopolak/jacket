// Meow hash, a fast 128-bit non-cryptographic hash built on AES instructions.
//
// [MeowHash] hashes a buffer in one call; [meow_state] with [MeowBegin], [MeowAbsorb] and [MeowEnd] takes it
// in pieces. The result lives in a vector register: read it with [MeowU64From]. Only x64
// CPUs with AES-NI have it: on one without, the program stops with a message.
//
// Input needs no alignment or padding, and the hash never reads outside the bytes it is given: one-shot hashing reads
// `Len` bytes, each `MeowAbsorb` reads its chunk's `Len` bytes, and the finishing `MeowEnd` of a state reads the
// bytes it buffered. Null is valid for zero-length input. A seed is 128 bytes, and so is a non-null `Store128` output.

#load "data.jai";
#load "registers.jai";
#load "finalize.jai";
#load "stream.jai";

#scope_module
Lanes :: #import "internal/hash/meow-lanes";
