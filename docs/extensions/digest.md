# Digest

`Extensions/Digest` computes cryptographic digests, checksums and fast hashes through one interface, and replaces the older `Md5` and `Meow_Portable`. `digest(.SHA256, data)` returns a result of exactly the right size, `begin`, `update` and `finish` compute it in pieces, and `checksum` gives a checksum as an integer:

```jai
#import "Basic";
#import "Extensions/Digest";

main :: () {
    print("%\n", to_hex(digest(.SHA256, "abc")));

    hasher := begin(.SHA1);
    update(*hasher, "a");
    update(*hasher, "bc");
    print("%\n", to_hex(finish(*hasher)));

    print("%\n", checksum(.CRC32, "123456789"));

    code := hmac(.SHA256, "key", "message");
    print("%\n", equal(code, hmac(.SHA256, "key", "message")));
}
```

```text
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
a9993e364706816aba3e25717850c26c9cd0d89d
3421780262
true
```

`CRC32C` runs the `crc32` instruction on x86-64 processors with SSE4.2 and reads tables elsewhere and at compile time; the result is the same.

MD5, SHA-1 and the SHA-2 family are written in Jai and run on every target, the interpreter and wasm included, with no branch or lookup that depends on the data. MD5 and SHA-1 are broken, so use them only where a format or protocol asks for them.

| Algorithm | Result | |
| --- | --- | --- |
| `MD5`, `SHA1` | 16, 20 bytes | weak |
| `SHA224`, `SHA256`, `SHA384`, `SHA512`, `SHA512_256` | 28, 32, 48, 64, 32 bytes | FIPS 180-4 |
| `CRC32`, `CRC32C`, `ADLER32` | 4 bytes | checksums |
| `CRC64` | 8 bytes | checksum (CRC-64/WE) |
| `XXH32`, `XXH64`, `FNV1A_32`, `FNV1A_64` | 4, 8, 4, 8 bytes | fast hashes |

Results are `Sum(N)` values with `bytes: [N] u8`, such as `Sha256_Sum`, and checksums hold their number big-endian, the way it's usually written.

## The procedures

`digest(A, data)` takes a `string` or `[] u8`. With `begin(A, seed)`, `update`, `finish`, `reset` and `copy` any split of the data gives the same result, and using a finished hasher is an error until `reset`. `digest_file(A, path)` streams a file through in blocks, using `Extensions/File`. `checksum(A, data, seed)` returns a 32- or 64-bit result as an integer, where `seed` continues an earlier value for CRC, Adler and FNV or seeds xxHash, and `crc32(data, value)` and `adler32(data, value)` do the same as `u32` without a hasher, which leaves less code to check in a program that only needs these. `to_hex`, `write_hex` and `from_hex` convert strictly between results and hex text, and `digest_size`, `block_size` and `is_cryptographic` describe an algorithm.

`equal` compares two results, strings or byte slices in time that doesn't depend on where they differ, while `equal_bytes` stops at the first difference and isn't for secrets.

## Keys, codes and passwords

A digest of a key and some data doesn't authenticate the data, so a message authentication code is `hmac(A, key, data)` (RFC 2104, with MD5, SHA-1 or SHA-2), compared with `equal` and never `==`. `hkdf(A, secret, salt, info, output)` (RFC 5869) derives key material of up to 255 digests from a secret, returning false when `output` is longer, with `hkdf_extract` and `hkdf_expand` as its two halves.

No digest here is for storing passwords, since a fast hash lets an attacker try billions of guesses a second. `pbkdf2_hmac(A, password, salt, iterations, output)` (RFC 8018) derives a key of any length from a password, with a random salt and many iterations, returning false for fewer than one; a password hash built for the purpose in a library is the other choice.

```jai
#import "Basic";
#import "Extensions/Digest";

main :: () {
    session: [32] u8;
    assert(hkdf(.SHA256, "shared secret", "salt", "session keys", session));

    verifier: [32] u8;
    assert(pbkdf2_hmac(.SHA256, "correct horse", "a random salt", 600000, verifier));
}
```

## Hashes for tables

`fx_hash`, `xxh3`, `xxh64`, `fnv1a` and `meow` take a key (an integer, enum, `bool`, pointer, `string` or `[] u8`) and return a `u64`, so they can be passed where a hash is wanted, as in `hash = fx_hash`, and `combine(a, b)` mixes two for a key with several parts. `xxh3` is the 64-bit form with seed 0 over whole bytes. `meow_lanes(bytes, seed)` gives the two published 64-bit lanes of Meow hash 0.5, following its zlib-licensed scalar algorithm (`LICENSE-meow_hash` in the module).

## Coming from `Md5` and `Meow_Portable`

`md5_begin`, `md5_update`, `md5_finish`, `md5_digest` and `md5_hex` are now `begin(.MD5)`, `update`, `finish`, `digest(.MD5, ...)` and `to_hex`, and `Meow_Portable.hash_bytes` is `meow_lanes`.

There's no streaming HMAC or XXH3, no SHA-NI or Arm SHA path and no BLAKE2 or BLAKE3. The area map is in [organization](organization.md).
