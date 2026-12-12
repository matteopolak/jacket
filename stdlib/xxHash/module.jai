// Bindings to the xxHash library: fast non-cryptographic 32- and 64-bit hashes of a buffer
// (`native_XXH32`, `native_XXH64`), or of data fed in pieces (`XXH64_reset`, `XXH64_update`, `XXH64_digest`).

// test: skip_on(.WASM, reason = "links a native C library that has no wasm build")

#load "declarations.jai";

// The hash of `length` bytes at `input`; `seed` alters the result predictably.
native_XXH32 :: XXH32;
native_XXH64 :: XXH64;
