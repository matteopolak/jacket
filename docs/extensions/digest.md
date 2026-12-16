# Digest

`#import "Extensions/Digest"` computes digests, checksums and fast hashes in one shape. It replaces `Md5` and `Meow_Portable`.

```jai
#import "Extensions/Digest";

sum := digest(.SHA256, "abc");               // a Sha256_Sum: exactly 32 bytes
text := to_hex(sum);                          // "ba7816bf..."

h := begin(.SHA1);                            // the same in pieces
update(*h, "a");
update(*h, "bc");
sum1 := finish(*h);

crc := checksum(.CRC32, "123456789");         // 0xCBF43926, as an integer
```

MD5, SHA-1 and the SHA-2 family are written in Jai. They run on every target (wasm and the interpreter too) and have no data-dependent branch or lookup. Three warnings, repeated in the docs of each: MD5 and SHA-1 are broken, so use them only for formats and protocols that ask for them; no digest here is for storing passwords; and a digest is not a message authentication code.

| Algorithm | Result | Notes |
| --- | --- | --- |
| `MD5`, `SHA1` | 16, 20 bytes | weak |
| `SHA224`, `SHA256`, `SHA384`, `SHA512`, `SHA512_256` | 28, 32, 48, 64, 32 bytes | FIPS 180-4 |
| `CRC32`, `CRC32C`, `ADLER32` | 4 bytes | checksums |
| `XXH32`, `XXH64`, `FNV1A_32`, `FNV1A_64` | 4, 8, 4, 8 bytes | fast hashes |

| Procedure | What it does |
| --- | --- |
| `digest(A, data)` | the result of `A` over a `string` or `[] u8` |
| `begin(A, seed)`, `update`, `finish`, `reset`, `copy` | the same in pieces; any split gives the same result; using a finished hasher is an error until `reset` |
| `digest_file(A, path)` | streams a file through the hasher in blocks (uses `Extensions/File`) |
| `checksum(A, data, seed)` | a 32- or 64-bit algorithm's result as an integer; `seed` continues an earlier value (CRC, Adler, FNV) or seeds xxHash |
| `to_hex`, `write_hex`, `from_hex` | hex text and back, strictly |
| `equal_bytes` | whether two results are the same bytes (not constant-time) |
| `digest_size`, `block_size`, `is_cryptographic` | facts about an algorithm |

Results are `Sum(N)` values with `bytes: [N] u8` (`Md5_Sum`, `Sha256_Sum`, ...). Checksums hold their number big-endian, the way it is usually written.

## Fast hashes for tables

`fx_hash`, `xxh3`, `xxh64`, `fnv1a` and `meow` each take a key (an integer, enum, `bool`, pointer, `string` or `[] u8`) and return a `u64`, so they can be named where a hash is wanted (`hash = fx_hash`). `combine(a, b)` mixes two hashes for a key with several parts. `meow_lanes(bytes, seed)` gives the two published 64-bit lanes of Meow hash 0.5; the code follows Meow's zlib-licensed scalar algorithm (the license is `LICENSE-meow_hash` in the module).

## Moved

`Md5`'s `md5_begin`, `md5_update`, `md5_finish`, `md5_digest` and `md5_hex` are `begin(.MD5)`, `update`, `finish`, `digest(.MD5, ...)` and `to_hex`. `Meow_Portable.hash_bytes` is `meow_lanes`. The RFC 1321 vectors and the Meow tests moved with them.

## Not built yet

HMAC, HKDF and the constant-time `equal` (they need mbedTLS bindings), the SHA-NI and Arm SHA instruction paths, BLAKE2/BLAKE3. `xxh3` is the 64-bit form with seed 0, as a one-shot on whole bytes; there is no streaming XXH3 `Algorithm` yet. The plan is in [organization](organization.md).
