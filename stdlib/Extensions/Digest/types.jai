// The algorithms, the fixed-size results and the running state.

// Every summary this module can compute. `MD5` and `SHA1` are weak: they are here for formats and protocols that ask for
// them. The checksums and fast hashes (`CRC32` and below) are not cryptographic at all.
Algorithm :: enum {
    MD5;
    SHA1;
    SHA224;
    SHA256;
    SHA384;
    SHA512;
    SHA512_256;
    CRC32;
    CRC32C;
    CRC64;
    ADLER32;
    XXH32;
    XXH64;
    FNV1A_32;
    FNV1A_64;
}

// A result of exactly `N` bytes, so a digest can never be the wrong length. Checksums and the fast hashes hold their
// number in big-endian order, the way it is usually written (`cbf43926` for the CRC-32 of "123456789").
Sum :: struct($N: int) {
    bytes: [N] u8;
}

Md5_Sum :: Sum(16);
Sha1_Sum :: Sum(20);
Sha224_Sum :: Sum(28);
Sha256_Sum :: Sum(32);
Sha384_Sum :: Sum(48);
Sha512_Sum :: Sum(64);
Sha512_256_Sum :: Sum(32);
Crc32_Sum :: Sum(4);
Crc32c_Sum :: Sum(4);
Crc64_Sum :: Sum(8);
Adler32_Sum :: Sum(4);
Xxh32_Sum :: Sum(4);
Xxh64_Sum :: Sum(8);
Fnv1a_32_Sum :: Sum(4);
Fnv1a_64_Sum :: Sum(8);
Meow_Sum :: Sum(16);

// Running state for one algorithm, from `begin`. It is plain data with no heap use: copy it to branch a computation, and
// do not share one between threads.
Hasher :: struct($A: Algorithm) {
    state: Engine;
}

// The size of the result of `algorithm` in bytes.
//
// ```jai
// #import "Extensions/Digest";
// assert(digest_size(.MD5) == 16 && digest_size(.SHA256) == 32 && digest_size(.CRC32) == 4);
// ```
digest_size :: (algorithm: Algorithm) -> int {
    if algorithm == {
        case .MD5; return 16;
        case .SHA1; return 20;
        case .SHA224; return 28;
        case .SHA256; return 32;
        case .SHA384; return 48;
        case .SHA512; return 64;
        case .SHA512_256; return 32;
        case .CRC64; return 8;
        case .XXH64; return 8;
        case .FNV1A_64; return 8;
        case; return 4;
    }
}

// The input block size of `algorithm` in bytes, as HMAC needs it; `0` for the algorithms that read their input a byte at
// a time.
//
// ```jai
// #import "Extensions/Digest";
// assert(block_size(.SHA256) == 64 && block_size(.SHA512) == 128 && block_size(.CRC32) == 0);
// ```
block_size :: (algorithm: Algorithm) -> int {
    if algorithm == {
        case .MD5; #through;
        case .SHA1; #through;
        case .SHA224; #through;
        case .SHA256; return 64;
        case .SHA384; #through;
        case .SHA512; #through;
        case .SHA512_256; return 128;
        case .XXH32; return 16;
        case .XXH64; return 32;
        case; return 0;
    }
}

// Whether `algorithm` is meant to resist an attacker who wants two inputs with one result. Always `false` for `MD5` and
// `SHA1` (broken) and for the checksums and fast hashes.
//
// ```jai
// #import "Extensions/Digest";
// assert(is_cryptographic(.SHA256) && !is_cryptographic(.MD5) && !is_cryptographic(.CRC32));
// ```
is_cryptographic :: (algorithm: Algorithm) -> bool {
    if algorithm == {
        case .SHA224; #through;
        case .SHA256; #through;
        case .SHA384; #through;
        case .SHA512; #through;
        case .SHA512_256; return true;
        case; return false;
    }
}

#scope_module

// All state of every algorithm, so one set of procedures serves them all. Which fields mean what depends on `algorithm`.
Engine :: struct {
    algorithm: Algorithm;
    words32: [8] u32;
    words64: [8] u64;
    pending: [128] u8;
    pending_count: s64;
    total_bytes: u64;
    seed: u64;
    finished: bool;
}
