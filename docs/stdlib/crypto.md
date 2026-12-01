# Crypto helpers

`stdlib/internal/crypto/` holds private stdlib modules: SHA-1/256/384/512 (`sha.jai`), HMAC-SHA-256 and PBKDF2 (`hmac.jai`), and OS random bytes (`random.jai`). They exist for the Postgres client's SCRAM authentication. Internal sources can only be imported from inside `stdlib/`, so public modules re-export what they need.

## What each file offers

- `sha.jai`: `sha1`, `sha256`, `sha384` and `sha512` take a string and return the digest array. SHA-256 also has `sha256_block_state` and `sha256_continue`, which let a caller hash from a saved state after a fixed 64-byte prefix.
- `hmac.jai`: `hmac_sha256(key, message)` and `pbkdf2_hmac_sha256(password, salt, iterations)` (32-byte key only). Both compute the inner and outer padded-key states once, so PBKDF2 costs two compressions per iteration.
- `random.jai`: `random_bytes(out: [] u8) -> bool` calls `getentropy` on macOS and Linux (at most 256 bytes per call), or `BCryptGenRandom` with the system-preferred RNG on Windows. It returns false on failure. Never fall back to a weaker source.

## What it relies on

`Basic`, and libc (`getentropy`) or `bcrypt` on Windows.

## Tests

`stdlib/Hash/tests/crypto-*.jai` use RFC 4231, RFC 7914 and FIPS 180 vectors. They run natively and with `-interp`.

## Changing it

- The SHA-256 round loop writes its rotations out by hand. A call per rotation made `-interp` about three times slower.
- `hash_blocks` has a `prefix` parameter (bytes already absorbed) used by `sha256_continue`. The default keeps the plain digests unchanged.
- A longer PBKDF2 output needs a block counter in `alloc_salt` and a loop over blocks.
