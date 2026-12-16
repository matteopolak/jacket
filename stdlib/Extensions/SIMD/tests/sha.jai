// The SHA instruction procedures of Extensions/SIMD against the FIPS 180-4 example digests, and the
// instruction results against the portable code: every procedure is called on pseudo-random
// operands at compile time (where it computes with ordinary operations) and at run time (where a
// native build runs the instruction when the processor has it), and the two must agree.
#import "Basic";
SIMD :: #import "Extensions/SIMD";

using SIMD;

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;
    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

vec4 :: (a: u32, b: u32, c: u32, d: u32) -> u32x4 {
    v: u32x4;
    v.lanes = .[a, b, c, d];
    return v;
}

vec2 :: (a: u64, b: u64) -> u64x2 {
    v: u64x2;
    v.lanes = .[a, b];
    return v;
}

// ---- messages ----

// The message, 0x80, zeros and the bit count as `length_bytes` big-endian bytes, in blocks of
// `block` bytes.
padded :: (text: string, block: int, length_bytes: int) -> [..] u8 {
    bytes: [..] u8;
    for text array_add(*bytes, it);

    array_add(*bytes, 0x80);
    while bytes.count % block != block - length_bytes array_add(*bytes, 0);

    bit_count := cast(u64) text.count * 8;

    for 1..length_bytes - 8 array_add(*bytes, 0);
    for < 0..7 array_add(*bytes, cast,trunc(u8) (bit_count >> (it * 8)));

    return bytes;
}

be32 :: (p: *u8) -> u32 {
    return ((cast(u32) p[0]) << 24) | ((cast(u32) p[1]) << 16) | ((cast(u32) p[2]) << 8) | p[3];
}

be64 :: (p: *u8) -> u64 {
    return ((cast(u64) be32(p)) << 32) | be32(p + 4);
}

// ---- SHA-1 and SHA-256 with the arm instructions ----

SHA1_K :: u32.[0x5a827999, 0x6ed9eba1, 0x8f1bbcdc, 0xca62c1d6];

sha1_arm :: (text: string) -> [5] u32 {
    h := u32.[0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    bytes := padded(text, 64, 8);

    for block: 0..bytes.count / 64 - 1 {
        w: [4] u32x4;

        for g: 0..3 {
            p := *bytes[block * 64 + 16 * g];
            w[g] = vec4(be32(p), be32(p + 4), be32(p + 8), be32(p + 12));
        }

        abcd := vec4(h[0], h[1], h[2], h[3]);
        e0 := h[4];

        for g: 0..19 {
            if g >= 4 w[g % 4] = sha1su1(sha1su0(w[g % 4], w[(g + 1) % 4], w[(g + 2) % 4]), w[(g + 3) % 4]);

            wk := w[g % 4] + splat(u32x4, SHA1_K[g / 5]);
            e1 := sha1h(abcd[0]);

            if g < 5 abcd = sha1c(abcd, e0, wk);
            else if g < 10 abcd = sha1p(abcd, e0, wk);
            else if g < 15 abcd = sha1m(abcd, e0, wk);
            else abcd = sha1p(abcd, e0, wk);

            e0 = e1;
        }

        for 0..3 h[it] += abcd[it];

        h[4] += e0;
    }

    return h;
}

SHA256_K :: u32.[
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

SHA256_INIT :: u32.[0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];

sha256_k4 :: (g: int) -> u32x4 {
    return vec4(SHA256_K[4 * g], SHA256_K[4 * g + 1], SHA256_K[4 * g + 2], SHA256_K[4 * g + 3]);
}

sha256_arm :: (text: string) -> [8] u32 {
    h := SHA256_INIT;
    bytes := padded(text, 64, 8);

    for block: 0..bytes.count / 64 - 1 {
        m: [4] u32x4;

        for g: 0..3 {
            p := *bytes[block * 64 + 16 * g];
            m[g] = vec4(be32(p), be32(p + 4), be32(p + 8), be32(p + 12));
        }

        abcd := vec4(h[0], h[1], h[2], h[3]);
        efgh := vec4(h[4], h[5], h[6], h[7]);

        for g: 0..15 {
            if g >= 4 m[g % 4] = sha256su1(sha256su0(m[g % 4], m[(g + 1) % 4]), m[(g + 2) % 4], m[(g + 3) % 4]);

            wk := m[g % 4] + sha256_k4(g);
            before := abcd;

            abcd = sha256h(abcd, efgh, wk);
            efgh = sha256h2(efgh, before, wk);
        }

        for 0..3 {
            h[it] += abcd[it];
            h[it + 4] += efgh[it];
        }
    }

    return h;
}

// ---- SHA-1 and SHA-256 with the x86 instructions ----

// The words run from the top lane down in SHA-1 vectors.
sha1_x86 :: (text: string) -> [5] u32 {
    h := u32.[0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    bytes := padded(text, 64, 8);

    for block: 0..bytes.count / 64 - 1 {
        w: [20] u32x4;

        for g: 0..3 {
            p := *bytes[block * 64 + 16 * g];
            w[g] = vec4(be32(p + 12), be32(p + 8), be32(p + 4), be32(p));
        }

        for g: 4..19 {
            t := sha1msg1(w[g - 4], w[g - 3]);
            t = vec4(t[0] ^ w[g - 2][0], t[1] ^ w[g - 2][1], t[2] ^ w[g - 2][2], t[3] ^ w[g - 2][3]);
            w[g] = sha1msg2(t, w[g - 1]);
        }

        abcd := vec4(h[3], h[2], h[1], h[0]);
        prev: u32x4;

        for g: 0..19 {
            we: u32x4;

            if g == 0 {
                we = w[0];
                we.lanes[3] += h[4];
            } else {
                we = sha1nexte(prev, w[g]);
            }

            prev = abcd;
            abcd = sha1rnds4(abcd, we, g / 5);
        }

        we := sha1nexte(prev, vec4(0, 0, 0, 0));

        h[0] += abcd[3];
        h[1] += abcd[2];
        h[2] += abcd[1];
        h[3] += abcd[0];
        h[4] += we[3];
    }

    return h;
}

sha256_x86 :: (text: string) -> [8] u32 {
    h := SHA256_INIT;
    bytes := padded(text, 64, 8);

    for block: 0..bytes.count / 64 - 1 {
        w: [16] u32x4;

        for g: 0..3 {
            p := *bytes[block * 64 + 16 * g];
            w[g] = vec4(be32(p), be32(p + 4), be32(p + 8), be32(p + 12));
        }

        for g: 4..15 {
            t := sha256msg1(w[g - 4], w[g - 3]);
            m2 := w[g - 2];
            m1 := w[g - 1];

            t = t + vec4(m2[1], m2[2], m2[3], m1[0]);
            w[g] = sha256msg2(t, m1);
        }

        abef := vec4(h[5], h[4], h[1], h[0]);
        cdgh := vec4(h[7], h[6], h[3], h[2]);

        for g: 0..15 {
            wk := w[g] + sha256_k4(g);
            cd := sha256rnds2(cdgh, abef, wk);
            ab := sha256rnds2(abef, cd, vec4(wk[2], wk[3], 0, 0));

            abef = ab;
            cdgh = cd;
        }

        h[0] += abef[3];
        h[1] += abef[2];
        h[4] += abef[1];
        h[5] += abef[0];
        h[2] += cdgh[3];
        h[3] += cdgh[2];
        h[6] += cdgh[1];
        h[7] += cdgh[0];
    }

    return h;
}

// ---- SHA-512 with the arm instructions ----

SHA512_K :: u64.[
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc,
    0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65,
    0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df,
    0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30,
    0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec,
    0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178,
    0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

SHA512_INIT :: u64.[
    0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
    0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
];

sha512_arm :: (text: string) -> [8] u64 {
    h := SHA512_INIT;
    bytes := padded(text, 128, 16);

    for block: 0..bytes.count / 128 - 1 {
        m: [8] u64x2;

        for j: 0..7 {
            p := *bytes[block * 128 + 16 * j];
            m[j] = vec2(be64(p), be64(p + 8));
        }

        ab := vec2(h[0], h[1]);
        cd := vec2(h[2], h[3]);
        ef := vec2(h[4], h[5]);
        gh := vec2(h[6], h[7]);

        for j: 0..39 {
            if j >= 8 {
                far := m[(j + 4) % 8];
                near := m[(j + 5) % 8];

                m[j % 8] = sha512su1(sha512su0(m[j % 8], m[(j + 1) % 8]), m[(j + 7) % 8], vec2(far[1], near[0]));
            }

            kw := m[j % 8] + vec2(SHA512_K[2 * j], SHA512_K[2 * j + 1]);
            hw := gh + vec2(kw[1], kw[0]);
            x := vec2(ef[1], gh[0]);
            y := vec2(cd[1], ef[0]);
            t := sha512h(hw, x, y);
            next_ef := cd + t;
            next_ab := sha512h2(t, cd, ab);

            gh = ef;
            ef = next_ef;
            cd = ab;
            ab = next_ab;
        }

        h[0] += ab[0];
        h[1] += ab[1];
        h[2] += cd[0];
        h[3] += cd[1];
        h[4] += ef[0];
        h[5] += ef[1];
        h[6] += gh[0];
        h[7] += gh[1];
    }

    return h;
}

same_words :: (got: [] $T, want: [] T) -> bool {
    if got.count != want.count return false;
    for got if it != want[it_index] return false;
    return true;
}

LONG :: "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
LONG_512 :: "abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu";

check_digests :: () {
    if can_call_arm_sha2() {
        expect(same_words(sha1_arm("abc"), u32.[0xa9993e36, 0x4706816a, 0xba3e2571, 0x7850c26c, 0x9cd0d89d]), "sha1 arm abc");
        expect(same_words(sha1_arm(LONG), u32.[0x84983e44, 0x1c3bd26e, 0xbaae4aa1, 0xf95129e5, 0xe54670f1]), "sha1 arm two blocks");
        expect(same_words(sha1_arm(""), u32.[0xda39a3ee, 0x5e6b4b0d, 0x3255bfef, 0x95601890, 0xafd80709]), "sha1 arm empty");
        expect(same_words(sha256_arm("abc"), u32.[0xba7816bf, 0x8f01cfea, 0x414140de, 0x5dae2223, 0xb00361a3, 0x96177a9c, 0xb410ff61, 0xf20015ad]), "sha256 arm abc");
        expect(same_words(sha256_arm(LONG), u32.[0x248d6a61, 0xd20638b8, 0xe5c02693, 0x0c3e6039, 0xa33ce459, 0x64ff2167, 0xf6ecedd4, 0x19db06c1]), "sha256 arm two blocks");
        expect(same_words(sha256_arm(""), u32.[0xe3b0c442, 0x98fc1c14, 0x9afbf4c8, 0x996fb924, 0x27ae41e4, 0x649b934c, 0xa495991b, 0x7852b855]), "sha256 arm empty");
    }

    if can_call_arm_sha512() {
        expect(same_words(sha512_arm("abc"), u64.[0xddaf35a193617aba, 0xcc417349ae204131, 0x12e6fa4e89a97ea2, 0x0a9eeee64b55d39a, 0x2192992a274fc1a8, 0x36ba3c23a3feebbd, 0x454d4423643ce80e, 0x2a9ac94fa54ca49f]), "sha512 arm abc");
        expect(same_words(sha512_arm(""), u64.[0xcf83e1357eefb8bd, 0xf1542850d66d8007, 0xd620e4050b5715dc, 0x83f4a921d36ce9ce, 0x47d0d13c5d85f2b0, 0xff8318d2877eec2f, 0x63b931bd47417a81, 0xa538327af927da3e]), "sha512 arm empty");
        expect(same_words(sha512_arm(LONG_512), u64.[0x8e959b75dae313da, 0x8cf4f72814fc143f, 0x8f7779c6eb9f7fa1, 0x7299aeadb6889018, 0x501d289e4900f7e4, 0x331b99dec4b5433a, 0xc7d329eeb6dd2654, 0x5e96e55b874be909]), "sha512 arm two blocks");
    }

    if can_call_x86_sha() {
        expect(same_words(sha1_x86("abc"), u32.[0xa9993e36, 0x4706816a, 0xba3e2571, 0x7850c26c, 0x9cd0d89d]), "sha1 x86 abc");
        expect(same_words(sha1_x86(LONG), u32.[0x84983e44, 0x1c3bd26e, 0xbaae4aa1, 0xf95129e5, 0xe54670f1]), "sha1 x86 two blocks");
        expect(same_words(sha256_x86("abc"), u32.[0xba7816bf, 0x8f01cfea, 0x414140de, 0x5dae2223, 0xb00361a3, 0x96177a9c, 0xb410ff61, 0xf20015ad]), "sha256 x86 abc");
        expect(same_words(sha256_x86(LONG), u32.[0x248d6a61, 0xd20638b8, 0xe5c02693, 0x0c3e6039, 0xa33ce459, 0x64ff2167, 0xf6ecedd4, 0x19db06c1]), "sha256 x86 two blocks");
    }
}

// ---- the instructions against the portable code ----

// A pseudo-random sequence (xorshift), the same wherever it runs.
next_random :: (state: *u64) -> u64 {
    x := state.*;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    state.* = x;

    return x;
}

random4 :: (state: *u64) -> u32x4 {
    a := next_random(state);
    b := next_random(state);
    return vec4(cast,trunc(u32) a, cast,trunc(u32) (a >> 32), cast,trunc(u32) b, cast,trunc(u32) (b >> 32));
}

random2 :: (state: *u64) -> u64x2 {
    return vec2(next_random(state), next_random(state));
}

mix :: (digest: u64, v: u32x4) -> u64 {
    for 0..3 digest = (digest ^ v[it]) * 0x100000001b3;
    return digest;
}

mix2 :: (digest: u64, v: u64x2) -> u64 {
    for 0..1 digest = (digest ^ v[it]) * 0x100000001b3;
    return digest;
}

// One digest per procedure of the results on `ROUNDS` operand sets, for the procedures that can be
// called here: 0 to 9 are the x86 ones, 10 to 19 the arm SHA-1 and SHA-256 ones and 20 to 23 the arm
// SHA-512 ones.
ROUNDS :: 200;
PROCEDURES :: 24;

all_procedures :: () -> [PROCEDURES] u64 {
    out: [PROCEDURES] u64;
    state: u64 = 0x9e3779b97f4a7c15;
    basis: u64 = 0xcbf29ce484222325;

    for 0..PROCEDURES - 1 out[it] = basis;

    for 1..ROUNDS {
        a := random4(*state);
        b := random4(*state);
        c := random4(*state);
        p := random2(*state);
        q := random2(*state);
        r := random2(*state);
        scalar := cast,trunc(u32) next_random(*state);

        if can_call_x86_sha() {
            out[0] = mix(out[0], sha1rnds4(a, b, 0));
            out[1] = mix(out[1], sha1rnds4(a, b, 1));
            out[2] = mix(out[2], sha1rnds4(a, b, 2));
            out[3] = mix(out[3], sha1rnds4(a, b, 3));
            out[4] = mix(out[4], sha1nexte(a, b));
            out[5] = mix(out[5], sha1msg1(a, b));
            out[6] = mix(out[6], sha1msg2(a, b));
            out[7] = mix(out[7], sha256rnds2(a, b, c));
            out[8] = mix(out[8], sha256msg1(a, b));
            out[9] = mix(out[9], sha256msg2(a, b));
        }

        if can_call_arm_sha2() {
            out[10] = mix(out[10], sha1c(a, scalar, b));
            out[11] = mix(out[11], sha1p(a, scalar, b));
            out[12] = mix(out[12], sha1m(a, scalar, b));
            out[13] = (out[13] ^ sha1h(scalar)) * 0x100000001b3;
            out[14] = mix(out[14], sha1su0(a, b, c));
            out[15] = mix(out[15], sha1su1(a, b));
            out[16] = mix(out[16], sha256h(a, b, c));
            out[17] = mix(out[17], sha256h2(a, b, c));
            out[18] = mix(out[18], sha256su0(a, b));
            out[19] = mix(out[19], sha256su1(a, b, c));
        }

        if can_call_arm_sha512() {
            out[20] = mix2(out[20], sha512h(p, q, r));
            out[21] = mix2(out[21], sha512h2(p, q, r));
            out[22] = mix2(out[22], sha512su0(p, q));
            out[23] = mix2(out[23], sha512su1(p, q, r));
        }
    }

    return out;
}

PORTABLE :: #run all_procedures();

NAMES :: string.[
    "sha1rnds4 0", "sha1rnds4 1", "sha1rnds4 2", "sha1rnds4 3", "sha1nexte", "sha1msg1", "sha1msg2",
    "sha256rnds2", "sha256msg1", "sha256msg2", "sha1c", "sha1p", "sha1m", "sha1h", "sha1su0", "sha1su1",
    "sha256h", "sha256h2", "sha256su0", "sha256su1", "sha512h", "sha512h2", "sha512su0", "sha512su1",
];

check_against_portable :: () {
    got := all_procedures();

    for 0..PROCEDURES - 1 {
        callable := ifx it < 10 then can_call_x86_sha() else (ifx it < 20 then can_call_arm_sha2() else can_call_arm_sha512());

        // A procedure that cannot be called here was not called above, and has nothing to compare.
        if callable expect(got[it] == PORTABLE[it], tprint("% differs from the portable code", NAMES[it]));
    }
}

main :: () {
    check_digests();
    check_against_portable();

    if failures exit(1);

    print("ok\n");
}

//= stdout
//| ok
