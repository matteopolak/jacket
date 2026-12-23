// Digests, checksums and fast hashes, in one shape.
//
// `digest(.SHA256, data)` gives a result of exactly the right size; `begin`, `update` and `finish` do the same in
// pieces; `to_hex` and `from_hex` turn results into text and back. MD5, SHA-1 and SHA-2 are written in Jai, so they run
// on every target, the interpreter and wasm included, and their code has no data-dependent branch or lookup. CRC-32,
// CRC-32C, CRC-64/WE, Adler-32, FNV-1a and xxHash are here as well, and `checksum` gives them as plain integers.
//
// Three things to know. MD5 and SHA-1 are broken: use them for formats and protocols that ask for them, not for
// security. No digest is for storing passwords (use a slow, salted password hash). And a digest is not a message
// authentication code: a digest of key and data is not authentication, so use `hmac` (and `equal` to compare codes). `hkdf` derives keys
// from a secret.
//
// ```jai
// #import "Extensions/Digest";
// sum := digest(.SHA256, "abc");
// assert(to_hex(sum) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
// assert(checksum(.CRC32, "123456789") == 0xCBF43926);
// ```

#scope_file
#import "Basic";

#load "types.jai";
#load "constants.jai";
#load "md5.jai";
#load "sha.jai";
#load "checksums.jai";
#load "crc_hardware.jai";
#load "xxh3.jai";
#load "engine.jai";
#load "meow.jai";
#load "api.jai";
#load "keyed.jai";
#load "fast.jai";
#load "text.jai";
