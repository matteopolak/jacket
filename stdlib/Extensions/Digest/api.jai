// One shot, incremental and file digests, and checksums as numbers.

#import "Basic";
F :: #import "Extensions/File";

// A running computation for `A`, empty so far. `seed` starts the xxHash algorithms with that seed; for the CRCs,
// `ADLER32` and the FNV algorithms it is the value of an earlier computation to continue (`0` starts afresh); the SHA
// family and MD5 ignore it.
//
// MD5 and SHA-1 are weak, and no digest here is for storing passwords or is a message authentication code: a digest of key and data is not
// authentication.
//
// ```jai
// #import "Extensions/Digest";
// h := begin(.SHA256);
// update(*h, "a");
// update(*h, "bc");
// assert(to_hex(finish(*h)) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
// ```
begin :: ($A: Algorithm, seed: u64 = 0) -> Hasher(A) {
    h: Hasher(A);

    h.state = engine_start(A, seed);

    return h;
}

// Feeds `data`, a `string` or a `[] u8`. Pieces of any size, empty ones too, give the result of the pieces joined.
//
// ```jai
// #import "Extensions/Digest";
// whole := digest(.SHA1, "message digest");
// h := begin(.SHA1);
// update(*h, "message ");
// update(*h, cast([] u8) "digest");
// assert(equal_bytes(finish(*h), whole));
// ```
update :: (h: *Hasher($A), data: $T) {
    assert(!h.state.finished, "Digest: update after finish; call reset first");
    engine_update(*h.state, view_of(data));
}

// Ends the computation and returns the result. Using the hasher again is an error until `reset`.
//
// ```jai
// #import "Extensions/Digest";
// h := begin(.MD5);
// sum := finish(*h);
// assert(to_hex(sum) == "d41d8cd98f00b204e9800998ecf8427e");
// ```
finish :: (h: *Hasher($A)) -> Sum(digest_size(A)) {
    assert(!h.state.finished, "Digest: finish called twice; call reset first");

    sum: Sum(digest_size(A));

    engine_finish(*h.state, sum.bytes.data);
    h.state.finished = true;

    return sum;
}

// Starts over with the same algorithm and seed.
//
// ```jai
// #import "Extensions/Digest";
// h := begin(.CRC32);
// update(*h, "abc");
// finish(*h);
// reset(*h);
// update(*h, "123456789");
// assert(to_hex(finish(*h)) == "cbf43926");
// ```
reset :: (h: *Hasher($A)) {
    h.state = engine_start(A, h.state.seed);
}

// A snapshot of a running computation, to hash a shared prefix once and continue two ways.
//
// ```jai
// #import "Extensions/Digest";
// prefix := begin(.SHA256);
// update(*prefix, "common ");
// other := copy(prefix);
// update(*prefix, "one");
// update(*other, "two");
// assert(!equal_bytes(finish(*prefix), finish(*other)));
// ```
copy :: (h: Hasher($A)) -> Hasher(A) {
    return h;
}

// The result of `A` over `data`, a `string` or a `[] u8`.
//
// ```jai
// #import "Extensions/Digest";
// assert(to_hex(digest(.SHA256, "")) == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
// assert(to_hex(digest(.MD5, "abc")) == "900150983cd24fb0d6963f7d28e17f72");
// ```
digest :: ($A: Algorithm, data: $T) -> Sum(digest_size(A)) {
    h := begin(A);

    update(*h, data);

    return finish(*h);
}

// A checksum or fast hash as one integer, for the algorithms of 32 or 64 bits (`CRC32`, `CRC32C`, `CRC64`, `ADLER32`,
// `XXH32`, `XXH64`, `FNV1A_32`, `FNV1A_64`). `CRC64` is CRC-64/WE. `seed` is as for `begin`.
//
// ```jai
// #import "Extensions/Digest";
// assert(checksum(.CRC32, "123456789") == 0xCBF43926);
// assert(checksum(.CRC64, "123456789") == 0x62EC59E3F1A4F00A);
// assert(checksum(.ADLER32, "Wikipedia") == 0x11E60398);
// // Continuing an earlier value gives the value of the whole.
// first := checksum(.CRC32, "12345");
// assert(checksum(.CRC32, "6789", first) == 0xCBF43926);
// ```
checksum :: ($A: Algorithm, data: $T, seed: u64 = 0) -> u64 {
    #assert digest_size(A) <= 8 "Digest: checksum is for the 32- and 64-bit algorithms";

    h := begin(A, seed);

    update(*h, data);

    sum := finish(*h);
    value: u64;

    for sum.bytes value = (value << 8) | it;

    return value;
}

// The CRC-32 of `data`, as `checksum(.CRC32, data, value)` gives it, without the code that a hasher of any algorithm
// carries: a program that only takes CRCs checks far less. Pass the previous result as `value` to continue.
//
// ```jai
// #import "Extensions/Digest";
// assert(crc32(cast([] u8) "123456789") == 0xCBF43926);
// assert(crc32(cast([] u8) "6789", crc32(cast([] u8) "12345")) == 0xCBF43926);
// ```
crc32 :: (data: [] u8, value: u32 = 0) -> u32 {
    return crc_update(value, *CRC32_TABLES, data);
}

// The Adler-32 of `data`, as `checksum(.ADLER32, data, value)` gives it, without the code of a hasher. Pass the previous
// result as `value` to continue; a new computation starts at `1`.
//
// ```jai
// #import "Extensions/Digest";
// assert(adler32(cast([] u8) "Wikipedia") == 0x11E60398);
// ```
adler32 :: (data: [] u8, value: u32 = 1) -> u32 {
    return adler_update(value, data);
}

// The result of `A` over the whole file at `path`, read in blocks so a large file is never held in memory.
//
// ```jai
// #import "Extensions/Digest";
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-digest-");
// defer Files.remove_temp_dir(*folder);
// path := Files.join(folder.path, "abc.txt");
// assert(!Files.failed(Files.write_text(path, "abc")));
// sum, failure := digest_file(.SHA1, path);
// assert(!Files.failed(failure));
// assert(to_hex(sum) == "a9993e364706816aba3e25717850c26c9cd0d89d");
// ```
digest_file :: ($A: Algorithm, path: string) -> Sum(digest_size(A)), F.Fs_Failure {
    stream, failure := F.open(path);

    if F.failed(failure) {
        none: Sum(digest_size(A));
        return none, failure;
    }

    h := begin(A);
    block: [65536] u8;

    while true {
        count, read_failure := F.read(*stream, block);

        if F.failed(read_failure) {
            F.close(*stream);
            none: Sum(digest_size(A));
            return none, read_failure;
        }

        if count == 0 break;

        update(*h, ([] u8).{ count, block.data });
    }

    closed := F.close(*stream);

    return finish(*h), closed;
}

// Whether two results are the same bytes. Not constant-time: use `equal` for secrets and authentication codes.
//
// ```jai
// #import "Extensions/Digest";
// assert(equal_bytes(digest(.MD5, "a"), digest(.MD5, "a")));
// assert(!equal_bytes(digest(.MD5, "a"), digest(.MD5, "b")));
// ```
equal_bytes :: (a: Sum($N), b: Sum(N)) -> bool {
    return memcmp(a.bytes.data, b.bytes.data, N) == 0;
}

#scope_module

view_of :: (data: $T) -> [] u8 {
    #if T == string return .{ data.count, data.data };
    else #if T == [] u8 return data;
    else #assert false "Digest: data is a string or a [] u8";
}
