// test: only(.X64, reason = "x86-64 `#asm`")
// The SHA extension instructions as instructions: the SHA-1 and SHA-256 digests of
// asm-f16c-sha-gfni.jai in `#asm SHA` blocks, which a native build runs as the real instructions.
// They run only where cpuid reports SHA-NI; anywhere else the program says why it did not.
#import "Basic";

failures := 0;

expect :: (name: string, got: u64, want: u64) {
    if got != want {
        print("FAIL %: got 0x%, want 0x%\n", name, formatInt(got, base = 16), formatInt(want, base = 16));
        failures += 1;
    }
}

// ---- SHA ----

be32 :: (p: *u8) -> u32 {
    return ((cast(u32) p[0]) << 24) | ((cast(u32) p[1]) << 16) | ((cast(u32) p[2]) << 8) | p[3];
}

// Pad a message into 64-byte blocks of big-endian words.
pad_message :: (text: string) -> [..] u32 {
    bytes: [..] u8;
    for text array_add(*bytes, it);

    array_add(*bytes, 0x80);
    while bytes.count % 64 != 56 array_add(*bytes, 0);

    bit_count := cast(u64) text.count * 8;
    for < 0..7 array_add(*bytes, cast,trunc(u8) (bit_count >> (it * 8)));

    words: [..] u32;
    for i: 0..bytes.count / 4 - 1 array_add(*words, be32(*bytes[4 * i]));

    return words;
}

sha1_rounds :: (abcd: *u32, we: *u32, $func: int) {
    #asm SHA {
        movdqu.x s:, [abcd];
        movdqu.x w:, [we];
        sha1rnds4 s, w, func;
        movdqu.x [abcd], s;
    }
}

// SHA-1 vectors hold four words with the earliest in the top dword.
sha1 :: (text: string) -> [5] u32 {
    h := u32.[0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];
    words := pad_message(text);

    for block: 0..words.count / 16 - 1 {
        w: [20][4] u32;
        for g: 0..3 for j : 0..3 w[g][3 - j] = words[block * 16 + 4 * g + j];

        for g: 4..19 {
            m4, m3, m2, m1, dst := w[g - 4].data, w[g - 3].data, w[g - 2].data, w[g - 1].data, w[g].data;

            #asm SHA {
                movdqu.x t:, [m4];
                movdqu.x u:, [m3];
                sha1msg1 t, u;
                movdqu.x u, [m2];
                pxor.x t, u;
                movdqu.x u, [m1];
                sha1msg2 t, u;
                movdqu.x [dst], t;
            }
        }

        abcd := u32.[h[3], h[2], h[1], h[0]];
        prev: [4] u32;
        we: [4] u32;

        for g: 0..19 {
            pw, pp, pa, pe := w[g].data, prev.data, abcd.data, we.data;

            if g == 0 {
                e0 := u32.[0, 0, 0, h[4]];
                pz := e0.data;
                #asm { movdqu.x x:, [pz]; movdqu.x y:, [pw]; paddd.x x, y; movdqu.x [pe], x; }
            } else {
                // E for these rounds is A from four rounds back, rotated.
                #asm SHA { movdqu.x x:, [pp]; movdqu.x y:, [pw]; sha1nexte x, y; movdqu.x [pe], x; }
            }

            prev = abcd;
            if g < 5 sha1_rounds(pa, pe, 0);
            else if g < 10 sha1_rounds(pa, pe, 1);
            else if g < 15 sha1_rounds(pa, pe, 2);
            else sha1_rounds(pa, pe, 3);
        }

        zero: [4] u32;
        pp, pz, pe := prev.data, zero.data, we.data;

        #asm SHA { movdqu.x x:, [pp]; movdqu.x y:, [pz]; sha1nexte x, y; movdqu.x [pe], x; }
        h[0] += abcd[3];
        h[1] += abcd[2];
        h[2] += abcd[1];
        h[3] += abcd[0];
        h[4] += we[3];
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

// SHA-256 message vectors hold four words with the earliest in the low dword; the
// state is split into ABEF and CDGH (A and C in the top dwords).
sha256 :: (text: string) -> [8] u32 {
    h := u32.[
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    k := SHA256_K;
    words := pad_message(text);

    for block: 0..words.count / 16 - 1 {
        w: [16][4] u32;
        for g: 0..3 for j : 0..3 w[g][j] = words[block * 16 + 4 * g + j];

        for g: 4..15 {
            m4, m3, m2, m1, dst := w[g - 4].data, w[g - 3].data, w[g - 2].data, w[g - 1].data, w[g].data;

            #asm SHA {
                movdqu.x t:, [m4];
                movdqu.x u:, [m3];
                sha256msg1 t, u;
                movdqu.x u, [m1];
                movdqu.x v:, [m2];
                palignr.x u, v, 4;
                paddd.x t, u;
                movdqu.x u, [m1];
                sha256msg2 t, u;
                movdqu.x [dst], t;
            }
        }

        abef := u32.[h[5], h[4], h[1], h[0]];
        cdgh := u32.[h[7], h[6], h[3], h[2]];

        for g: 0..15 {
            pw, pk, p1, p2 := w[g].data, *k[4 * g], abef.data, cdgh.data;

            #asm SHA {
                movdqu.x ab:, [p1];
                movdqu.x cd:, [p2];
                movdqu.x wk:, [pw];
                movdqu.x kk:, [pk];
                paddd.x wk, kk;
                sha256rnds2 cd, ab, wk;
                pshufd.x wk, wk, 0x0e;
                sha256rnds2 ab, cd, wk;
                movdqu.x [p1], ab;
                movdqu.x [p2], cd;
            }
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

digest_matches :: (got: [] u32, want: [] u32) -> bool {
    if got.count != want.count return false;
    for got if it != want[it_index] return false;
    return true;
}

check_sha :: () {
    long :: "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    // FIPS 180-4 example digests.
    d := sha1("abc");

    expect("sha1 abc", cast(u64) digest_matches(d, u32.[0xa9993e36, 0x4706816a, 0xba3e2571, 0x7850c26c, 0x9cd0d89d]), 1);
    d = sha1(long);
    expect("sha1 two blocks", cast(u64) digest_matches(d, u32.[0x84983e44, 0x1c3bd26e, 0xbaae4aa1, 0xf95129e5, 0xe54670f1]), 1);
    d = sha1("");
    expect("sha1 empty", cast(u64) digest_matches(d, u32.[0xda39a3ee, 0x5e6b4b0d, 0x3255bfef, 0x95601890, 0xafd80709]), 1);
    e := sha256("abc");

    expect("sha256 abc", cast(u64) digest_matches(e, u32.[0xba7816bf, 0x8f01cfea, 0x414140de, 0x5dae2223, 0xb00361a3, 0x96177a9c, 0xb410ff61, 0xf20015ad]), 1);
    e = sha256(long);
    expect("sha256 two blocks", cast(u64) digest_matches(e, u32.[0x248d6a61, 0xd20638b8, 0xe5c02693, 0x0c3e6039, 0xa33ce459, 0x64ff2167, 0xf6ecedd4, 0x19db06c1]), 1);
    e = sha256("");
    expect("sha256 empty", cast(u64) digest_matches(e, u32.[0xe3b0c442, 0x98fc1c14, 0x9afbf4c8, 0x996fb924, 0x27ae41e4, 0x649b934c, 0xa495991b, 0x7852b855]), 1);

    // A legacy SHA instruction keeps the bytes above the xmm register.
    {
        wide: [8] u32;
        for *wide it.* = 0x0101_0101 * cast(u32) (it_index + 1);

        pw := wide.data;

        #asm SHA, AVX {
            movdqu.y r:, [pw];
            movdqu.y s:, [pw];
            sha1msg1 r, s;
            movdqu.y [pw], r;
        }

        expect("sha keeps upper", cast(u64) (wide[4] == 0x0505_0505 && wide[7] == 0x0808_0808), 1);
    }
}

#if CPU == .X64 {
    has_sha_ni :: () -> bool {
        a: u32 = 0;
        b: u32;
        c: u32 = 0;
        d: u32;

        #asm { cpuid a, b, c, d; }

        if a < 7 return false;

        a = 7;
        c = 0;
        #asm { cpuid a, b, c, d; }

        return (b & (1 << 29)) != 0;
    }
}

main :: () {
    #if CPU == .X64 {
        if !has_sha_ni() {
            print("skip: the processor has no SHA-NI (cpuid leaf 7, ebx bit 29)\n");
            return;
        }

        check_sha();
        if failures exit(1);

        print("ok\n");
    } else {
        print("skip: not an x86-64 build\n");
    }
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Ours: x86 instruction results from the CPU definitions, lowered by jaic's #asm backend
