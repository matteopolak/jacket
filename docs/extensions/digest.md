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
| `hmac(A, key, data)` | a message authentication code (HMAC, RFC 2104) with MD5, SHA-1 or a SHA-2 algorithm |
| `hkdf(A, ikm, salt, info, output)`, `hkdf_extract`, `hkdf_expand` | HKDF (RFC 5869): key material of up to 255 digests derived from a secret; `false` when `output` is longer |
| `pbkdf2_hmac(A, password, salt, iterations, output)` | PBKDF2 (RFC 8018): a key of any length derived from a password; `false` for fewer than one iteration |
| `equal` | whether two results, strings or byte slices are the same, in time that does not depend on where they differ |
| `equal_bytes` | whether two results are the same bytes (stops at the first difference; not for secrets) |
| `digest_size`, `block_size`, `is_cryptographic` | facts about an algorithm |

Results are `Sum(N)` values with `bytes: [N] u8` (`Md5_Sum`, `Sha256_Sum`, ...). Checksums hold their number big-endian, the way it is usually written.

## Keys, codes and passwords

The plain hashes are not message authentication codes: a digest of a key and data does not authenticate the data. Use `hmac`, and compare codes with `equal`, never `==` or `equal_bytes`. `hmac` and `hkdf` are written in Jai on the digests above, run on every target and need no library. No digest here is for storing passwords: a fast hash lets an attacker try billions of guesses a second, so derive keys from passwords with `pbkdf2_hmac`, a random salt and many iterations, or with a password hash from a library built for it.

```jai
#import "Extensions/Digest";

code := hmac(.SHA256, key, message);          // a Sha256_Sum
ok := equal(code, received_code);             // constant-time

session: [32] u8;
assert(hkdf(.SHA256, shared_secret, salt, "session keys", session));

verifier: [32] u8;
assert(pbkdf2_hmac(.SHA256, password, random_salt, 600000, verifier));
```

## Fast hashes for tables

`fx_hash`, `xxh3`, `xxh64`, `fnv1a` and `meow` each take a key (an integer, enum, `bool`, pointer, `string` or `[] u8`) and return a `u64`, so they can be named where a hash is wanted (`hash = fx_hash`). `combine(a, b)` mixes two hashes for a key with several parts. `meow_lanes(bytes, seed)` gives the two published 64-bit lanes of Meow hash 0.5; the code follows Meow's zlib-licensed scalar algorithm (the license is `LICENSE-meow_hash` in the module).

## Tests against published data

`tests/sha-conformance.jai` checks SHA-1, SHA-224, SHA-256, SHA-384, SHA-512 and SHA-512/256 against NIST's byte-oriented CAVP vectors: every short and long message (whole and in two pieces) and the Monte Carlo test. `tests/checksum-conformance.jai` checks the check value of CRC-32/ISO-HDLC and CRC-32/ISCSI from the reveng CRC catalogue, both CRCs and Adler-32 over many inputs, and XXH32, XXH64 and XXH3 (seed 0) at every length and seed of xxHash's `sanity_test_vectors.h`. `tools/digest_conformance/fetch.py` pins the sources and checks each catalogue entry against a bit-by-bit CRC of its parameters; `jacket test` runs it when the data is missing.

## Moved

`Md5`'s `md5_begin`, `md5_update`, `md5_finish`, `md5_digest` and `md5_hex` are `begin(.MD5)`, `update`, `finish`, `digest(.MD5, ...)` and `to_hex`. `Meow_Portable.hash_bytes` is `meow_lanes`. The RFC 1321 vectors and the Meow tests moved with them.

## Not built yet

A streaming HMAC, the SHA-NI and Arm SHA instruction paths, BLAKE2/BLAKE3. `xxh3` is the 64-bit form with seed 0, as a one-shot on whole bytes; there is no streaming XXH3 `Algorithm` yet. The area map is in [organization](organization.md).
