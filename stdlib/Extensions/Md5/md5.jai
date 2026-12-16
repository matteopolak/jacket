#import "Basic";

// The 16 bytes of an MD5 digest, first byte first, as RFC 1321 writes them.
Md5_Digest :: struct {
    bytes: [16] u8;
}

// A running MD5 computation. Start one with `md5_begin`, feed it with `md5_update` and end it with `md5_finish`. A state
// is plain data: copy it to branch a computation, and do not share one between threads.
Md5_State :: struct {
    words: [4] u32;
    pending: [64] u8;
    pending_count: s64;
    total_bytes: u64;
}

// A state for an empty input.
//
// ```jai
// #import "Extensions/Md5";
// state := md5_begin();
// assert(md5_hex(md5_finish(*state)) == "d41d8cd98f00b204e9800998ecf8427e");
// ```
md5_begin :: () -> Md5_State {
    state: Md5_State;

    state.words = .[0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];
    return state;
}

// Adds `data` to the input. Pieces of any size, including empty ones, give the digest of the pieces joined.
//
// ```jai
// #import "Extensions/Md5";
// state := md5_begin();
// md5_update(*state, "message ");
// md5_update(*state, "digest");
// hex := md5_hex(md5_finish(*state));
// defer free(hex);
// assert(hex == "f96b697d7cb7938d525a2f31aaf161d0");
// ```
md5_update :: (state: *Md5_State, data: string) {
    state.total_bytes += cast(u64) data.count;
    at := 0;

    if state.pending_count > 0 {
        take := min(64 - state.pending_count, data.count);

        memcpy(state.pending.data + state.pending_count, data.data, take);
        state.pending_count += take;
        at = take;

        if state.pending_count < 64 return;

        transform(state, state.pending.data);
        state.pending_count = 0;
    }

    while data.count - at >= 64 {
        transform(state, data.data + at);
        at += 64;
    }

    rest := data.count - at;

    if rest > 0 {
        memcpy(state.pending.data, data.data + at, rest);
        state.pending_count = rest;
    }
}

// Ends the computation and returns the digest. The state is spent: call `md5_begin` for a new input.
//
// ```jai
// #import "Extensions/Md5";
// state := md5_begin();
// md5_update(*state, "abc");
// digest := md5_finish(*state);
// assert(digest.bytes[0] == 0x90 && digest.bytes[15] == 0x72);
// ```
md5_finish :: (state: *Md5_State) -> Md5_Digest {
    bit_count := state.total_bytes * 8;
    padding: [72] u8;

    padding[0] = 0x80;

    // Pad to 56 bytes within a block, then the length in bits, low byte first.
    pad := 56 - state.pending_count;
    if pad <= 0 pad += 64;

    for 0..7 padding[pad + it] = cast,trunc(u8) (bit_count >> (it * 8));

    // `md5_update` counts what it is given; the padding is not part of the input, so give it back afterwards.
    md5_update(state, string.{ pad + 8, padding.data });

    digest: Md5_Digest;

    for 0..15 digest.bytes[it] = cast,trunc(u8) (state.words[it / 4] >> ((it % 4) * 8));

    return digest;
}

// The digest of `data` held whole in memory.
//
// ```jai
// #import "Extensions/Md5";
// digest := md5_digest("");
// assert(digest.bytes[0] == 0xd4 && digest.bytes[15] == 0x7e);
// ```
md5_digest :: (data: string) -> Md5_Digest {
    state := md5_begin();

    md5_update(*state, data);
    return md5_finish(*state);
}

// The digest as 32 lowercase hex characters, in a string the caller frees.
//
// ```jai
// #import "Extensions/Md5";
// hex := md5_hex(md5_digest("a"));
// defer free(hex);
// assert(hex == "0cc175b9c0f1b6a831c399e269772661");
// ```
md5_hex :: (digest: Md5_Digest) -> string {
    result := alloc_string(32);

    for 0..15 {
        result.data[it * 2] = "0123456789abcdef"[digest.bytes[it] >> 4];
        result.data[it * 2 + 1] = "0123456789abcdef"[digest.bytes[it] & 15];
    }

    return result;
}

// Whether two digests are the same 16 bytes.
md5_digests_equal :: (a: Md5_Digest, b: Md5_Digest) -> bool {
    return memcmp(a.bytes.data, b.bytes.data, 16) == 0;
}

#scope_file

transform :: (state: *Md5_State, block: *u8) {
    words: [16] u32;

    for i: 0..15 {
        word: u32;
        for byte: 0..3 word |= (cast(u32) block[i * 4 + byte]) << (byte * 8);
        words[i] = word;
    }

    a := state.words[0];
    b := state.words[1];
    c := state.words[2];
    d := state.words[3];

    for i: 0..63 {
        f: u32;
        g: s64;

        if i < 16 {
            f = (b & c) | (~b & d);
            g = i;
        } else if i < 32 {
            f = (d & b) | (~d & c);
            g = (5 * i + 1) % 16;
        } else if i < 48 {
            f = b ^ c ^ d;
            g = (3 * i + 5) % 16;
        } else {
            f = c ^ (b | ~d);
            g = (7 * i) % 16;
        }

        value := a + f + SINES[i] + words[g];
        shift := ROTATIONS[i];
        next := b + ((value << shift) | (value >> (32 - shift)));

        a = d;
        d = c;
        c = b;
        b = next;
    }

    state.words[0] += a;
    state.words[1] += b;
    state.words[2] += c;
    state.words[3] += d;
}

ROTATIONS: [64] u32 : .[
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
    5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
    4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
    6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21
];

// floor(2^32 * abs(sin(i + 1))), RFC 1321's table T.
SINES: [64] u32 : .[
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391
];
