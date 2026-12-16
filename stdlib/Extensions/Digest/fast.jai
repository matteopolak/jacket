// Quick 64-bit hashes of a key, for hash tables and anything else that wants a number. Each is a plain procedure
// `(key) -> u64` you can name where a hash is wanted (`hash = fx_hash`). A key is an integer, an enum, a `bool`, a pointer,
// a `string` or a `[] u8`. None of them is for security.

// A multiply-and-fold hash: the cheapest, and good for integers and short keys.
//
// ```jai
// #import "Extensions/Digest";
// assert(fx_hash(1) != fx_hash(2));
// assert(fx_hash("key") == fx_hash(cast([] u8) "key"));
// ```
fx_hash :: (key: $T) -> u64 {
    #if T == string return fx_bytes(.{ key.count, key.data });
    else #if T == [] u8 return fx_bytes(key);
    else return fx_word(word_of(key));
}

// XXH64 of the key, so a string gives the value other programs get from XXH64 with seed 0. An integer is hashed as its
// eight bytes, lowest first.
//
// ```jai
// #import "Extensions/Digest";
// assert(xxh64("abc") == 0x44BC2CF5AD770999);
// assert(xxh64("") == 0xEF46DB3751D8E999);
// ```
xxh64 :: (key: $T) -> u64 {
    #if T == string return xxh64_oneshot(.{ key.count, key.data }, 0);
    else #if T == [] u8 return xxh64_oneshot(key, 0);
    else {
        bytes := word_bytes(word_of(key));

        return xxh64_oneshot(.{ 8, bytes.data }, 0);
    }
}

// XXH3, 64 bits, with seed 0: fast on long strings, and the value other programs get from XXH3. An integer is hashed as its
// eight bytes, lowest first.
//
// ```jai
// #import "Extensions/Digest";
// assert(xxh3("") == 0x2D06800538D394C2);
// assert(xxh3("a") == 16629034431890738719);
// ```
xxh3 :: (key: $T) -> u64 {
    #if T == string return xxh3_oneshot(.{ key.count, key.data });
    else #if T == [] u8 return xxh3_oneshot(key);
    else {
        bytes := word_bytes(word_of(key));

        return xxh3_oneshot(.{ 8, bytes.data });
    }
}

// FNV-1a, 64 bits: tiny, for short strings.
//
// ```jai
// #import "Extensions/Digest";
// assert(fnv1a("a") == 0xAF63DC4C8601EC8C);
// ```
fnv1a :: (key: $T) -> u64 {
    return hash_key(.FNV1A_64, key);
}

// Meow, folded to 64 bits (the two lanes xor-ed): for large byte views.
//
// ```jai
// #import "Extensions/Digest";
// lanes := meow_lanes(cast([] u8) "abc");
// assert(meow("abc") == lanes[0] ^ lanes[1]);
// ```
meow :: (key: $T) -> u64 {
    #if T == string lanes := meow_lanes(.{ key.count, key.data });
    else #if T == [] u8 lanes := meow_lanes(key);
    else {
        bytes := word_bytes(word_of(key));
        lanes := meow_lanes(.{ 8, bytes.data });
    }

    return lanes[0] ^ lanes[1];
}

// Mixes two hashes into one, for a key with several parts.
//
// ```jai
// #import "Extensions/Digest";
// assert(combine(fx_hash(1), fx_hash(2)) != combine(fx_hash(2), fx_hash(1)));
// ```
combine :: (a: u64, b: u64) -> u64 {
    return fx_word(rotate_left64(a, 5) ^ b);
}

#scope_module

FX_MULTIPLIER: u64 : (0x517CC1B7 << 32) | 0x27220A95;

fx_word :: inline (word: u64) -> u64 {
    product := word * FX_MULTIPLIER;

    return product ^ (product >> 32);
}

// Eight bytes at a time, the length last.
fx_bytes :: (bytes: [] u8) -> u64 {
    hash: u64 = cast(u64) bytes.count;
    at := 0;

    while bytes.count - at >= 8 {
        hash = (rotate_left64(hash, 5) ^ load64(bytes.data + at)) * FX_MULTIPLIER;
        at += 8;
    }

    tail: u64;
    shift := 0;

    while at < bytes.count {
        tail |= (cast(u64) bytes[at]) << shift;
        shift += 8;
        at += 1;
    }

    hash = (rotate_left64(hash, 5) ^ tail) * FX_MULTIPLIER;

    return hash ^ (hash >> 32);
}

// The eight bytes of `word`, lowest first, so a hash does not depend on the byte order of the target.
word_bytes :: (word: u64) -> [8] u8 {
    bytes: [8] u8;

    for 0..7 bytes[it] = cast,trunc(u8) (word >> (it * 8));

    return bytes;
}

// The key as one 64-bit number, for the keys that are numbers.
word_of :: (key: $T) -> u64 {
    #if type_info(T).type == .POINTER return cast(u64) cast(*void) key;
    else #if type_info(T).type == .INTEGER || type_info(T).type == .ENUM || type_info(T).type == .BOOL return cast,trunc(u64) key;
    else #assert false "Digest: a key is an integer, an enum, a bool, a pointer, a string or a [] u8";
}

hash_key :: ($A: Algorithm, key: $T) -> u64 {
    #if T == string return checksum(A, key);
    else #if T == [] u8 return checksum(A, key);
    else {
        bytes := word_bytes(word_of(key));

        return checksum(A, ([] u8).{ 8, bytes.data });
    }
}
