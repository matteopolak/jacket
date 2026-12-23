// Bindings to the xxHash library: fast non-cryptographic 64-bit hash of a buffer (`native_XXH64`), or of data fed in
// pieces (`XXH64_reset`, `XXH64_update`, `XXH64_digest`).

// test: skip_on(.WASM, reason = "links a native C library that has no wasm build")

using Bindings :: #import "Extensions/Bindings/XxHash";

// The hash of `length` bytes at `input`; `seed` alters the result predictably.
// Sources: [@lucasmeijer/once-campfire-jai, src/framework/kit/front_cache.jai:51], [@irvingwash/mechjet, modules/GLTF/test.jai:120], [@tracemyers/big-mango, build.jai:365]
native_XXH64 :: XXH64;
