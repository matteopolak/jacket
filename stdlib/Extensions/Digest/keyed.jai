// Message authentication codes, key derivation and comparison of secrets.
//
// Written in Jai on the digests of this module, so they run on every target, the interpreter and wasm included, and their
// code has no data-dependent branch or lookup. A key may be any length; one longer than the algorithm's block is hashed
// first, as RFC 2104 says. Keys and data are a `string` or a `[] u8`.

// The message authentication code of `data` under `key` (HMAC, RFC 2104), as long as the digest of `A`: `SHA224`, `SHA256`,
// `SHA384`, `SHA512` or `SHA512_256`, and the weak `MD5` and `SHA1` that older protocols still ask for. Compare it with
// another code with `equal`, never with `==`. A plain digest of key and data is not a message authentication code.
//
// ```jai
// #import "Extensions/Digest";
// code := hmac(.SHA256, "Jefe", "what do ya want for nothing?");
// assert(to_hex(code) == "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
// assert(equal(code, hmac(.SHA256, "Jefe", "what do ya want for nothing?")));
// ```
hmac :: ($A: Algorithm, key: $K, data: $T) -> Sum(digest_size(A)) {
    #assert keyed_algorithm(A) "Digest: hmac is for MD5, SHA1 and the SHA-2 algorithms";

    none: [] u8;

    return hmac_parts(A, view_of(key), view_of(data), none, none);
}

// The first step of HKDF (RFC 5869): a pseudorandom key from input keying material `ikm` and an optional `salt`, which may
// be empty. Use it when one key feeds `hkdf_expand` several times; otherwise call `hkdf`.
//
// ```jai
// #import "Extensions/Digest";
// prk := hkdf_extract(.SHA256, "input keying material", "salt");
// assert(digest_size(.SHA256) == prk.bytes.count);
// ```
hkdf_extract :: ($A: Algorithm, ikm: $I, salt: $S) -> Sum(digest_size(A)) {
    #assert keyed_algorithm(A) "Digest: hkdf is for MD5, SHA1 and the SHA-2 algorithms";

    salt_bytes := view_of(salt);
    zeros: [64] u8;

    // An empty salt is a string of zeros as long as the digest.
    if salt_bytes.count == 0 salt_bytes = ([] u8).{ digest_size(A), zeros.data };

    none: [] u8;

    return hmac_parts(A, salt_bytes, view_of(ikm), none, none);
}

// The second step of HKDF: fills `output` with keys derived from the pseudorandom key `prk` and the context `info`, which
// may be empty. Returns `false`, and writes nothing, when `output` is longer than 255 digests.
//
// ```jai
// #import "Extensions/Digest";
// prk := hkdf_extract(.SHA256, "input keying material", "salt");
// key: [32] u8;
// assert(hkdf_expand(.SHA256, prk, "encryption", key));
// ```
hkdf_expand :: ($A: Algorithm, prk: Sum(digest_size(A)), info: $I, output: [] u8) -> bool {
    #assert keyed_algorithm(A) "Digest: hkdf is for MD5, SHA1 and the SHA-2 algorithms";

    size :: #run digest_size(A);

    if output.count > 255 * size return false;

    key := ([] u8).{ size, prk.bytes.data };
    info_bytes := view_of(info);
    previous: Sum(size);
    counter: u8 = 1;
    written := 0;

    while written < output.count {
        before: [] u8;

        if written > 0 before = ([] u8).{ size, previous.bytes.data };

        block := hmac_parts(A, key, before, info_bytes, ([] u8).{ 1, *counter });
        count := output.count - written;

        if count > size count = size;

        memcpy(output.data + written, block.bytes.data, count);

        previous = block;
        written += count;
        counter += 1;
    }

    wipe(previous.bytes.data, size);

    return true;
}

// Derives `output.count` bytes of key from the input keying material `ikm`, an optional `salt` and an optional context
// `info` (HKDF, RFC 5869): the two steps above in one call. Returns `false`, and writes nothing, when `output` is longer
// than 255 digests of `A`.
//
// ```jai
// #import "Extensions/Digest";
// key: [32] u8;
// assert(hkdf(.SHA256, "shared secret", "salt", "session keys", key));
// ```
hkdf :: ($A: Algorithm, ikm: $I, salt: $S, info: $C, output: [] u8) -> bool {
    prk := hkdf_extract(A, ikm, salt);
    done := hkdf_expand(A, prk, info, output);

    wipe(prk.bytes.data, prk.bytes.count);

    return done;
}

// Derives `output.count` bytes of key from a `password` and a `salt` by repeating HMAC `iterations` times (PBKDF2, RFC 8018),
// for storing password verifiers and for protocols that ask for it, such as SCRAM. Use a random salt of 16 bytes or more per
// password, and as many iterations as the target hardware can bear (the SCRAM default is 4096; new designs ask for far
// more). Returns `false`, and writes nothing, when `iterations` is below 1 or `output` is longer than 2^32 - 1 digests of
// `A`.
//
// ```jai
// #import "Extensions/Digest";
// key: [20] u8;
// assert(pbkdf2_hmac(.SHA1, "password", "salt", 2, key));
// assert(key[0] == 0xEA && key[19] == 0x57);
// ```
pbkdf2_hmac :: ($A: Algorithm, password: $P, salt: $S, iterations: int, output: [] u8) -> bool {
    #assert keyed_algorithm(A) "Digest: pbkdf2_hmac is for MD5, SHA1 and the SHA-2 algorithms";

    size :: #run digest_size(A);
    block :: #run block_size(A);

    if iterations < 1 return false;
    if cast(u64) output.count > cast(u64) 0xFFFFFFFF * cast(u64) size return false;

    key := view_of(password);
    salt_bytes := view_of(salt);
    pad: [block] u8;

    if key.count > block {
        hashed := digest(A, key);

        memcpy(pad.data, hashed.bytes.data, hashed.bytes.count);
        wipe(hashed.bytes.data, hashed.bytes.count);
    } else if key.count > 0 {
        memcpy(pad.data, key.data, key.count);
    }

    // The padded key is absorbed once; every round continues from copies of these two states.
    inner := begin(A);
    outer := begin(A);
    mixed: [block] u8;

    for 0..block - 1 mixed[it] = pad[it] ^ 0x36;

    update(*inner, ([] u8).{ block, mixed.data });

    for 0..block - 1 mixed[it] = pad[it] ^ 0x5c;

    update(*outer, ([] u8).{ block, mixed.data });

    wipe(pad.data, block);
    wipe(mixed.data, block);

    index: u32 = 1;
    written := 0;

    while written < output.count {
        counter: [4] u8;

        for 0..3 counter[it] = cast,trunc(u8) (index >> ((3 - it) * 8));

        first := copy(inner);

        update(*first, salt_bytes);
        update(*first, ([] u8).{ 4, counter.data });

        first_sum := finish(*first);
        step := copy(outer);

        update(*step, ([] u8).{ size, first_sum.bytes.data });

        previous := finish(*step);
        total := previous;

        for 2..iterations {
            first = copy(inner);
            update(*first, ([] u8).{ size, previous.bytes.data });

            first_sum = finish(*first);
            step = copy(outer);
            update(*step, ([] u8).{ size, first_sum.bytes.data });

            previous = finish(*step);

            for 0..size - 1 total.bytes[it] ^= previous.bytes[it];
        }

        count := output.count - written;

        if count > size count = size;

        memcpy(output.data + written, total.bytes.data, count);

        wipe(first_sum.bytes.data, size);
        wipe(previous.bytes.data, size);
        wipe(total.bytes.data, size);

        written += count;
        index += 1;
    }

    wipe(*inner, size_of(type_of(inner)));
    wipe(*outer, size_of(type_of(outer)));

    return true;
}

// Whether two results are the same bytes, in time that does not depend on where they differ. Use it for message
// authentication codes, tokens and any other secret; `equal_bytes` stops at the first difference.
//
// ```jai
// #import "Extensions/Digest";
// assert(equal(hmac(.SHA256, "k", "m"), hmac(.SHA256, "k", "m")));
// assert(!equal(hmac(.SHA256, "k", "m"), hmac(.SHA256, "k", "n")));
// ```
equal :: (a: Sum($N), b: Sum(N)) -> bool {
    return same_bytes(([] u8).{ N, a.bytes.data }, ([] u8).{ N, b.bytes.data });
}

// Whether two byte strings are the same, in time that depends on their length and not on their content. Strings of
// different lengths are different; a length is not a secret here.
//
// ```jai
// #import "Extensions/Digest";
// assert(equal("token", "token") && !equal("token", "tokem") && !equal("token", "tokens"));
// ```
equal :: (a: string, b: string) -> bool {
    return same_bytes(view_of(a), view_of(b));
}

// Whether two byte arrays are the same, in time that depends on their length and not on their content.
equal :: (a: [] u8, b: [] u8) -> bool {
    return same_bytes(a, b);
}

#scope_module

// MD5, SHA-1 and SHA-2: the algorithms with a block size to key.
keyed_algorithm :: (algorithm: Algorithm) -> bool {
    return algorithm == .MD5 || algorithm == .SHA1 || is_cryptographic(algorithm);
}

// HMAC over `first`, `second` and `third` as one message, so a caller can join pieces without copying them.
hmac_parts :: ($A: Algorithm, key: [] u8, first: [] u8, second: [] u8, third: [] u8) -> Sum(digest_size(A)) {
    block :: #run block_size(A);

    pad: [block] u8;

    // A long key is hashed down; a short one is padded with zeros.
    if key.count > block {
        hashed := digest(A, key);

        memcpy(pad.data, hashed.bytes.data, hashed.bytes.count);
        wipe(hashed.bytes.data, hashed.bytes.count);
    } else if key.count > 0 {
        memcpy(pad.data, key.data, key.count);
    }

    mixed: [block] u8;

    for 0..block - 1 mixed[it] = pad[it] ^ 0x36;

    inner := begin(A);

    update(*inner, ([] u8).{ block, mixed.data });
    update(*inner, first);
    update(*inner, second);
    update(*inner, third);

    inner_sum := finish(*inner);

    for 0..block - 1 mixed[it] = pad[it] ^ 0x5c;

    outer := begin(A);

    update(*outer, ([] u8).{ block, mixed.data });
    update(*outer, ([] u8).{ inner_sum.bytes.count, inner_sum.bytes.data });

    result := finish(*outer);

    wipe(pad.data, block);
    wipe(mixed.data, block);
    wipe(inner_sum.bytes.data, inner_sum.bytes.count);
    wipe(*inner, size_of(type_of(inner)));
    wipe(*outer, size_of(type_of(outer)));

    return result;
}

// Overwrites `count` bytes of key material before it goes out of scope.
wipe :: (data: *void, count: int) {
    memset(data, 0, count);
}

// The bytes of `a` and `b` compared without a branch or an early exit that depends on their content.
same_bytes :: (a: [] u8, b: [] u8) -> bool {
    if a.count != b.count return false;

    difference: u8;

    for 0..a.count - 1 difference |= a[it] ^ b[it];

    return difference == 0;
}
