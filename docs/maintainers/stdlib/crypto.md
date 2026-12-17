# Crypto helpers

`stdlib/internal/crypto/random.jai` is the private source of operating-system random bytes for the Postgres client, WebSocket and UUID modules. Internal sources can only be imported from inside `stdlib/`, so public modules re-export what they need; `random_bytes` in [System](../../extensions/system.md) is the public form. Hashes, HMAC, HKDF and PBKDF2 are in [Digest](../../extensions/digest.md).

## What it offers

`random_bytes(out: [] u8) -> bool` calls `getentropy` on macOS and Linux (at most 256 bytes per call), or `BCryptGenRandom` with the system-preferred RNG on Windows. It returns false on failure. Never fall back to a weaker source.

## What it relies on

`Basic`, and libc (`getentropy`) or `bcrypt` on Windows.

## Tests

`stdlib/Hash/tests/crypto-random.jai` runs natively and with `-interp`.
