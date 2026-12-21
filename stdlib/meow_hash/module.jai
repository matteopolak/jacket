// Meow hash, a fast 128-bit non-cryptographic hash built on AES instructions.
//
// [MeowHash] hashes a buffer in one call; [meow_state] with [MeowBegin], [MeowAbsorb] and [MeowEnd] takes it
// in pieces. The result lives in a vector register: read it with [MeowU64From]. Only x64
// CPUs with AES-NI have it.
//
// Input needs no alignment or padding, and the hash never reads outside the bytes it is given: one-shot hashing reads
// `Len` bytes, streaming updates read each chunk's `Len` bytes, and `MeowAbsorbBlocks` needs `BlockCount * 256` readable
// bytes. Null is valid for zero-length input. Seeds and non-null stored-state outputs still need 128 bytes. `MeowMaskLen`
// and `MeowShiftAdjust` stay mutable; a mask that selects a byte outside the input yields zero for it.

#load "data.jai";
#load "registers.jai";
#load "finalize.jai";
#load "stream.jai";

#scope_module
Lanes :: #import "internal/hash/meow-lanes";
