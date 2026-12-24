// The SHA-1, SHA-256 and SHA-512 instructions of x86-64 (SHA-NI) and arm64, as procedures on
// vectors. A build for a processor that has them, or a procedure that asks for them with
// `#target_features`, compiles each call to the instruction; everywhere else (compile-time
// execution, other architectures) the same procedure computes the instruction's result with
// ordinary operations, so a result never depends on where it was computed.
//
// The x86 procedures are named after their instructions (`sha256rnds2`) and take the operands in
// the order of the Intel intrinsics. The arm procedures are named after theirs (`sha256h`) and
// take them in the order of the C intrinsics of the Arm C language extensions
// (`vsha256hq_u32(hash_abcd, hash_efgh, wk)`). Vectors keep the instruction's lane order: lane 0
// is the low 32 or 64 bits.
//
// Each procedure is compiled for its feature (`sha` on x86-64, `sha2` for SHA-1 and SHA-256 on
// arm64, `sha3` for SHA-512 on arm64), like a `#target_features` procedure: call it only where the
// processor has the feature. `can_call_x86_sha`, `can_call_arm_sha2` and `can_call_arm_sha512` say
// whether that holds here; use them to choose between a hardware path and portable code, as
// `pick_target` does for vector tiers.
//
// ```jai
// SIMD :: #import "Extensions/SIMD";
// using SIMD;
//
// // Four SHA-256 rounds with the schedule words already added to their constants.
// abcd := u32x4.{ lanes = .[0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a] };
// efgh := u32x4.{ lanes = .[0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19] };
// wk := u32x4.{ lanes = .[1, 2, 3, 4] };
//
// if can_call_arm_sha2() {
//     next_abcd := sha256h(abcd, efgh, wk);
//     next_efgh := sha256h2(efgh, abcd, wk);
// }
// ```

// Whether the x86 SHA procedures (`sha1rnds4`, `sha256rnds2`, ...) are safe to call: always where
// they compute with ordinary operations (compile-time execution, arm64 and other architectures),
// and on x86-64 where the processor has SHA-NI (32-bit x86 cannot detect it).
can_call_x86_sha :: () -> bool {
    if #compile_time return true;

    #if CPU == .X64 || ARCHITECTURE == .X86 {
        return cpu_features().sha;
    } else {
        return true;
    }
}

// Whether the arm SHA-1 and SHA-256 procedures (`sha1c`, `sha256h`, ...) are safe to call: always
// where they compute with ordinary operations, and on arm64 where the processor has them.
can_call_arm_sha2 :: () -> bool {
    if #compile_time return true;

    #if CPU == .ARM64 {
        return cpu_features().sha2;
    } else {
        return true;
    }
}

// Whether the arm SHA-512 procedures (`sha512h`, ...) are safe to call: always where they compute
// with ordinary operations, and on arm64 where the processor has them.
can_call_arm_sha512 :: () -> bool {
    if #compile_time return true;

    #if CPU == .ARM64 {
        return cpu_features().sha512;
    } else {
        return true;
    }
}

// ---- x86-64 ----

// Four SHA-1 rounds (`sha1rnds4`). `abcd` is the state with A in the top lane (lane 3), `we` the
// next four schedule words plus constants with E added to the top lane (see `sha1nexte`), and
// `function` the round function `0..3` (choose, parity, majority, parity).
//
// ```jai
// // The first four rounds of SHA-1 on an empty block of zeros.
// abcd := u32x4.{ lanes = .[0x10325476, 0x98badcfe, 0xefcdab89, 0x67452301] };
// we := u32x4.{ lanes = .[0, 0, 0, 0x1e555b89] };
// if can_call_x86_sha() result := sha1rnds4(abcd, we, 0);
// ```
sha1rnds4 :: (abcd: u32x4, we: u32x4, function: int) -> u32x4 #target_features "sha" {
    out: u32x4;
    ok: bool;

    if function == 0 ok = x86_sha1rnds4_0(*out, *abcd, *we);
    else if function == 1 ok = x86_sha1rnds4_1(*out, *abcd, *we);
    else if function == 2 ok = x86_sha1rnds4_2(*out, *abcd, *we);
    else ok = x86_sha1rnds4_3(*out, *abcd, *we);

    if !ok out = x86_sha1_rounds(abcd, we, function & 3);

    return out;
}

// `sha1nexte`: adds `a` rotated left by 30 (the E of the next four rounds) to the top lane of
// `words`, and keeps its other lanes.
//
// ```jai
// a := u32x4.{ lanes = .[0, 0, 0, 1] };
// words := u32x4.{ lanes = .[5, 6, 7, 8] };
// if can_call_x86_sha() {
//     r := sha1nexte(a, words);
//     assert(r[3] == 8 + (1 << 30));
// }
// ```
sha1nexte :: (a: u32x4, words: u32x4) -> u32x4 #target_features "sha" {
    out: u32x4;

    if !x86_sha1nexte(*out, *a, *words) {
        out = words;
        out.lanes[3] = words.lanes[3] + rotate_left32(a.lanes[3], 30);
    }

    return out;
}

// `sha1msg1`, the first step of the SHA-1 message schedule. Words run from the top lane down: the
// result is each word of `w` xor the word two places on, the last two taken from `v`.
//
// ```jai
// w := u32x4.{ lanes = .[1, 2, 4, 8] };
// v := u32x4.{ lanes = .[16, 32, 64, 128] };
// if can_call_x86_sha() result := sha1msg1(w, v);
// ```
sha1msg1 :: (w: u32x4, v: u32x4) -> u32x4 #target_features "sha" {
    out: u32x4;

    if !x86_sha1msg1(*out, *w, *v) {
        out.lanes[3] = w.lanes[1] ^ w.lanes[3];
        out.lanes[2] = w.lanes[0] ^ w.lanes[2];
        out.lanes[1] = v.lanes[3] ^ w.lanes[1];
        out.lanes[0] = v.lanes[2] ^ w.lanes[0];
    }

    return out;
}

// `sha1msg2`, the last step of the SHA-1 message schedule: each word of `x` xor the word of `y`
// after it (the last one uses the first result), rotated left by one. Words run from the top
// lane down.
//
// ```jai
// x := u32x4.{ lanes = .[1, 2, 3, 4] };
// y := u32x4.{ lanes = .[0, 0, 0, 0] };
// if can_call_x86_sha() result := sha1msg2(x, y);
// ```
sha1msg2 :: (x: u32x4, y: u32x4) -> u32x4 #target_features "sha" {
    out: u32x4;

    if !x86_sha1msg2(*out, *x, *y) {
        out.lanes[3] = rotate_left32(x.lanes[3] ^ y.lanes[2], 1);
        out.lanes[2] = rotate_left32(x.lanes[2] ^ y.lanes[1], 1);
        out.lanes[1] = rotate_left32(x.lanes[1] ^ y.lanes[0], 1);
        out.lanes[0] = rotate_left32(x.lanes[0] ^ out.lanes[3], 1);
    }

    return out;
}

// Two SHA-256 rounds (`sha256rnds2`). `cdgh` and `abef` hold the state (A and C in the top
// lanes of their vectors) and `wk` the schedule words plus constants of the two rounds in its
// two low lanes. The result is the new `abef`, and the new `cdgh` is the old `abef`: for the
// next two rounds pass the old `abef` as `cdgh`, the result as `abef` and the high half of `wk`.
//
// ```jai
// abef := u32x4.{ lanes = .[0x9b05688c, 0x510e527f, 0xbb67ae85, 0x6a09e667] };
// cdgh := u32x4.{ lanes = .[0x5be0cd19, 0x1f83d9ab, 0xa54ff53a, 0x3c6ef372] };
// wk := u32x4.{ lanes = .[0x428a2f98, 0x71374491, 0, 0] };
// if can_call_x86_sha() result := sha256rnds2(cdgh, abef, wk);
// ```
sha256rnds2 :: (cdgh: u32x4, abef: u32x4, wk: u32x4) -> u32x4 #target_features "sha" {
    out: u32x4;

    if !x86_sha256rnds2(*out, *cdgh, *abef, *wk) {
        out = x86_sha256_rounds2(cdgh, abef, wk);
    }

    return out;
}

// `sha256msg1`: adds the small sigma of the next word to each word of `w`; the word above lane 3
// comes from lane 0 of `v`.
//
// ```jai
// w := u32x4.{ lanes = .[1, 2, 3, 4] };
// v := u32x4.{ lanes = .[5, 6, 7, 8] };
// if can_call_x86_sha() result := sha256msg1(w, v);
// ```
sha256msg1 :: (w: u32x4, v: u32x4) -> u32x4 #target_features "sha" {
    out: u32x4;

    if !x86_sha256msg1(*out, *w, *v) {
        next := u32.[w.lanes[1], w.lanes[2], w.lanes[3], v.lanes[0]];

        for 0..3 out.lanes[it] = w.lanes[it] + small_sigma0_32(next[it]);
    }

    return out;
}

// `sha256msg2`, the last step of the SHA-256 message schedule: `x` plus the small sigma of two
// earlier words taken from `y`, then of the two words that gives.
//
// ```jai
// x := u32x4.{ lanes = .[1, 2, 3, 4] };
// y := u32x4.{ lanes = .[5, 6, 7, 8] };
// if can_call_x86_sha() result := sha256msg2(x, y);
// ```
sha256msg2 :: (x: u32x4, y: u32x4) -> u32x4 #target_features "sha" {
    out: u32x4;

    if !x86_sha256msg2(*out, *x, *y) {
        w0 := x.lanes[0] + small_sigma1_32(y.lanes[2]);
        w1 := x.lanes[1] + small_sigma1_32(y.lanes[3]);
        w2 := x.lanes[2] + small_sigma1_32(w0);
        w3 := x.lanes[3] + small_sigma1_32(w1);

        out.lanes = .[w0, w1, w2, w3];
    }

    return out;
}

// ---- arm64 SHA-1 ----

// Four SHA-1 rounds with the choose function (`sha1c`): `abcd` is the state (lane 0 is A), `e` the
// fifth state word and `wk` four schedule words plus constants. The result is the new `abcd`; the
// new `e` is `sha1h` of lane 0 of the old `abcd`.
//
// ```jai
// abcd := u32x4.{ lanes = .[0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476] };
// wk := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() {
//     next := sha1c(abcd, 0xc3d2e1f0, wk);
//     e := sha1h(abcd[0]);
// }
// ```
sha1c :: (abcd: u32x4, e: u32, wk: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;
    e_copy := e;

    if !arm_sha1c(*out, *abcd, *e_copy, *wk) out = arm_sha1_rounds(abcd, e, wk, 0);

    return out;
}

// Four SHA-1 rounds with the parity function (`sha1p`); see `sha1c`.
//
// ```jai
// abcd := u32x4.{ lanes = .[0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476] };
// wk := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() result := sha1p(abcd, 0xc3d2e1f0, wk);
// ```
sha1p :: (abcd: u32x4, e: u32, wk: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;
    e_copy := e;

    if !arm_sha1p(*out, *abcd, *e_copy, *wk) out = arm_sha1_rounds(abcd, e, wk, 1);

    return out;
}

// Four SHA-1 rounds with the majority function (`sha1m`); see `sha1c`.
//
// ```jai
// abcd := u32x4.{ lanes = .[0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476] };
// wk := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() result := sha1m(abcd, 0xc3d2e1f0, wk);
// ```
sha1m :: (abcd: u32x4, e: u32, wk: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;
    e_copy := e;

    if !arm_sha1m(*out, *abcd, *e_copy, *wk) out = arm_sha1_rounds(abcd, e, wk, 2);

    return out;
}

// `sha1h`: `x` rotated left by 30, the E of the next four SHA-1 rounds.
//
// ```jai
// if can_call_arm_sha2() assert(sha1h(1) == 1 << 30);
// ```
sha1h :: (x: u32) -> u32 #target_features "sha2" {
    out: u32;
    copy := x;

    if !arm_sha1h(*out, *copy) out = rotate_left32(x, 30);

    return out;
}

// `sha1su0`, the first step of the SHA-1 message schedule: the four words of `w0_3` xor the words
// two places on, taken from `w4_7` and `w8_11`.
//
// ```jai
// w := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() result := sha1su0(w, w, w);
// ```
sha1su0 :: (w0_3: u32x4, w4_7: u32x4, w8_11: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;

    if !arm_sha1su0(*out, *w0_3, *w4_7, *w8_11) {
        t := u32.[w0_3.lanes[2], w0_3.lanes[3], w4_7.lanes[0], w4_7.lanes[1]];

        for 0..3 out.lanes[it] = t[it] ^ w0_3.lanes[it] ^ w8_11.lanes[it];
    }

    return out;
}

// `sha1su1`, the last step of the SHA-1 message schedule: the four new words from `tw0_3` (the
// result of `sha1su0`) and `w12_15`.
//
// ```jai
// w := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() result := sha1su1(w, w);
// ```
sha1su1 :: (tw0_3: u32x4, w12_15: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;

    if !arm_sha1su1(*out, *tw0_3, *w12_15) {
        t0 := tw0_3.lanes[0] ^ w12_15.lanes[1];
        t1 := tw0_3.lanes[1] ^ w12_15.lanes[2];
        t2 := tw0_3.lanes[2] ^ w12_15.lanes[3];
        t3 := tw0_3.lanes[3];

        out.lanes = .[rotate_left32(t0, 1), rotate_left32(t1, 1), rotate_left32(t2, 1), rotate_left32(t3, 1) ^ rotate_left32(t0, 2)];
    }

    return out;
}

// ---- arm64 SHA-256 ----

// Four SHA-256 rounds (`sha256h`): `abcd` and `efgh` are the two halves of the state (lane 0 is A
// and E) and `wk` four schedule words plus constants. The result is the new `abcd`; the new `efgh`
// is `sha256h2(efgh, abcd, wk)`.
//
// ```jai
// abcd := u32x4.{ lanes = .[0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a] };
// efgh := u32x4.{ lanes = .[0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19] };
// wk := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() result := sha256h(abcd, efgh, wk);
// ```
sha256h :: (abcd: u32x4, efgh: u32x4, wk: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;

    if !arm_sha256h(*out, *abcd, *efgh, *wk) out = arm_sha256_rounds(abcd, efgh, wk, true);

    return out;
}

// Four SHA-256 rounds (`sha256h2`): the new `efgh`; see `sha256h`. The first two arguments are in
// the other order.
//
// ```jai
// abcd := u32x4.{ lanes = .[0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a] };
// efgh := u32x4.{ lanes = .[0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19] };
// wk := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() result := sha256h2(efgh, abcd, wk);
// ```
sha256h2 :: (efgh: u32x4, abcd: u32x4, wk: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;

    if !arm_sha256h2(*out, *efgh, *abcd, *wk) out = arm_sha256_rounds(abcd, efgh, wk, false);

    return out;
}

// `sha256su0`, the first step of the SHA-256 message schedule: `w0_3` plus the small sigma of the
// words one place on, the last one taken from `w4_7`.
//
// ```jai
// w := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() result := sha256su0(w, w);
// ```
sha256su0 :: (w0_3: u32x4, w4_7: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;

    if !arm_sha256su0(*out, *w0_3, *w4_7) {
        next := u32.[w0_3.lanes[1], w0_3.lanes[2], w0_3.lanes[3], w4_7.lanes[0]];

        for 0..3 out.lanes[it] = w0_3.lanes[it] + small_sigma0_32(next[it]);
    }

    return out;
}

// `sha256su1`, the last step of the SHA-256 message schedule: the four new words from `tw0_3` (the
// result of `sha256su0`), `w8_11` and `w12_15`.
//
// ```jai
// w := u32x4.{ lanes = .[1, 2, 3, 4] };
// if can_call_arm_sha2() result := sha256su1(w, w, w);
// ```
sha256su1 :: (tw0_3: u32x4, w8_11: u32x4, w12_15: u32x4) -> u32x4 #target_features "sha2" {
    out: u32x4;

    if !arm_sha256su1(*out, *tw0_3, *w8_11, *w12_15) {
        r0 := tw0_3.lanes[0] + small_sigma1_32(w12_15.lanes[2]) + w8_11.lanes[1];
        r1 := tw0_3.lanes[1] + small_sigma1_32(w12_15.lanes[3]) + w8_11.lanes[2];
        r2 := tw0_3.lanes[2] + small_sigma1_32(r0) + w8_11.lanes[3];
        r3 := tw0_3.lanes[3] + small_sigma1_32(r1) + w12_15.lanes[0];

        out.lanes = .[r0, r1, r2, r3];
    }

    return out;
}

// ---- arm64 SHA-512 ----

// Two SHA-512 rounds (`sha512h`). With the state words `a` to `h` and the two words
// `h + k + w` (round 0, high lane) and `g + k + w` (round 1, low lane) in `hw`, `x` is `[f, g]` and
// `y` is `[d, e]`. The result holds the first round's temporary value in its high lane and the
// second round's in its low lane; `sha512h2` finishes the new `a`.
//
// ```jai
// x := u64x2.{ lanes = .[1, 2] };
// if can_call_arm_sha512() result := sha512h(x, x, x);
// ```
sha512h :: (hw: u64x2, x: u64x2, y: u64x2) -> u64x2 #target_features "sha3" {
    out: u64x2;

    if !arm_sha512h(*out, *hw, *x, *y) {
        t_hi := ((y.lanes[1] & x.lanes[0]) ^ (~y.lanes[1] & x.lanes[1]))
            + big_sigma1_64(y.lanes[1]) + hw.lanes[1];
        e := t_hi + y.lanes[0];
        t_lo := ((e & y.lanes[1]) ^ (~e & x.lanes[0])) + big_sigma1_64(e) + hw.lanes[0];

        out.lanes = .[t_lo, t_hi];
    }

    return out;
}

// Two SHA-512 rounds (`sha512h2`): from the result `t` of `sha512h`, `x` as `[c, d]` and `y` as
// `[a, b]`, the new `[a, b]` after the two rounds; see `sha512h`.
//
// ```jai
// x := u64x2.{ lanes = .[1, 2] };
// if can_call_arm_sha512() result := sha512h2(x, x, x);
// ```
sha512h2 :: (t: u64x2, x: u64x2, y: u64x2) -> u64x2 #target_features "sha3" {
    out: u64x2;

    if !arm_sha512h2(*out, *t, *x, *y) {
        a := y.lanes[0];
        b := y.lanes[1];
        new_hi := ((x.lanes[0] & b) ^ (x.lanes[0] & a) ^ (b & a)) + big_sigma0_64(a) + t.lanes[1];
        new_lo := ((new_hi & a) ^ (new_hi & b) ^ (a & b)) + big_sigma0_64(new_hi) + t.lanes[0];

        out.lanes = .[new_lo, new_hi];
    }

    return out;
}

// `sha512su0`, the first step of the SHA-512 message schedule: `w0_1` plus the small sigma of the
// words one place on, the last one taken from `w2_3`.
//
// ```jai
// w := u64x2.{ lanes = .[1, 2] };
// if can_call_arm_sha512() result := sha512su0(w, w);
// ```
sha512su0 :: (w0_1: u64x2, w2_3: u64x2) -> u64x2 #target_features "sha3" {
    out: u64x2;

    if !arm_sha512su0(*out, *w0_1, *w2_3) {
        out.lanes = .[w0_1.lanes[0] + small_sigma0_64(w0_1.lanes[1]), w0_1.lanes[1] + small_sigma0_64(w2_3.lanes[0])];
    }

    return out;
}

// `sha512su1`, the last step of the SHA-512 message schedule: `s01_02` (the result of
// `sha512su0`) plus the small sigma of `w14_15` plus `w9_10`.
//
// ```jai
// w := u64x2.{ lanes = .[1, 2] };
// if can_call_arm_sha512() result := sha512su1(w, w, w);
// ```
sha512su1 :: (s01_02: u64x2, w14_15: u64x2, w9_10: u64x2) -> u64x2 #target_features "sha3" {
    out: u64x2;

    if !arm_sha512su1(*out, *s01_02, *w14_15, *w9_10) {
        for 0..1 out.lanes[it] = s01_02.lanes[it] + small_sigma1_64(w14_15.lanes[it]) + w9_10.lanes[it];
    }

    return out;
}

#scope_file

// The instructions themselves, each stores the result at its first address and says whether the
// backend ran the instruction: it did not in the interpreter, for a procedure without the feature
// and on the other architecture.
x86_sha1rnds4_0 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
x86_sha1rnds4_1 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
x86_sha1rnds4_2 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
x86_sha1rnds4_3 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
x86_sha1nexte :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
x86_sha1msg1 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
x86_sha1msg2 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
x86_sha256rnds2 :: (dst: *u32x4, a: *u32x4, b: *u32x4, wk: *u32x4) -> bool #intrinsic;
x86_sha256msg1 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
x86_sha256msg2 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
arm_sha1c :: (dst: *u32x4, abcd: *u32x4, e: *u32, wk: *u32x4) -> bool #intrinsic;
arm_sha1p :: (dst: *u32x4, abcd: *u32x4, e: *u32, wk: *u32x4) -> bool #intrinsic;
arm_sha1m :: (dst: *u32x4, abcd: *u32x4, e: *u32, wk: *u32x4) -> bool #intrinsic;
arm_sha1h :: (dst: *u32, x: *u32) -> bool #intrinsic;
arm_sha1su0 :: (dst: *u32x4, a: *u32x4, b: *u32x4, c: *u32x4) -> bool #intrinsic;
arm_sha1su1 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
arm_sha256h :: (dst: *u32x4, a: *u32x4, b: *u32x4, c: *u32x4) -> bool #intrinsic;
arm_sha256h2 :: (dst: *u32x4, a: *u32x4, b: *u32x4, c: *u32x4) -> bool #intrinsic;
arm_sha256su0 :: (dst: *u32x4, a: *u32x4, b: *u32x4) -> bool #intrinsic;
arm_sha256su1 :: (dst: *u32x4, a: *u32x4, b: *u32x4, c: *u32x4) -> bool #intrinsic;
arm_sha512h :: (dst: *u64x2, a: *u64x2, b: *u64x2, c: *u64x2) -> bool #intrinsic;
arm_sha512h2 :: (dst: *u64x2, a: *u64x2, b: *u64x2, c: *u64x2) -> bool #intrinsic;
arm_sha512su0 :: (dst: *u64x2, a: *u64x2, b: *u64x2) -> bool #intrinsic;
arm_sha512su1 :: (dst: *u64x2, a: *u64x2, b: *u64x2, c: *u64x2) -> bool #intrinsic;

rotate_left32 :: (x: u32, n: u32) -> u32 {
    return (x << n) | (x >> (32 - n));
}

rotate_right32 :: (x: u32, n: u32) -> u32 {
    return (x >> n) | (x << (32 - n));
}

rotate_right64 :: (x: u64, n: u64) -> u64 {
    return (x >> n) | (x << (64 - n));
}

small_sigma0_32 :: (x: u32) -> u32 {
    return rotate_right32(x, 7) ^ rotate_right32(x, 18) ^ (x >> 3);
}

small_sigma1_32 :: (x: u32) -> u32 {
    return rotate_right32(x, 17) ^ rotate_right32(x, 19) ^ (x >> 10);
}

big_sigma0_32 :: (x: u32) -> u32 {
    return rotate_right32(x, 2) ^ rotate_right32(x, 13) ^ rotate_right32(x, 22);
}

big_sigma1_32 :: (x: u32) -> u32 {
    return rotate_right32(x, 6) ^ rotate_right32(x, 11) ^ rotate_right32(x, 25);
}

small_sigma0_64 :: (x: u64) -> u64 {
    return rotate_right64(x, 1) ^ rotate_right64(x, 8) ^ (x >> 7);
}

small_sigma1_64 :: (x: u64) -> u64 {
    return rotate_right64(x, 19) ^ rotate_right64(x, 61) ^ (x >> 6);
}

big_sigma0_64 :: (x: u64) -> u64 {
    return rotate_right64(x, 28) ^ rotate_right64(x, 34) ^ rotate_right64(x, 39);
}

big_sigma1_64 :: (x: u64) -> u64 {
    return rotate_right64(x, 14) ^ rotate_right64(x, 18) ^ rotate_right64(x, 41);
}

choose32 :: (x: u32, y: u32, z: u32) -> u32 {
    return (x & y) | (~x & z);
}

parity32 :: (x: u32, y: u32, z: u32) -> u32 {
    return x ^ y ^ z;
}

majority32 :: (x: u32, y: u32, z: u32) -> u32 {
    return (x & y) | (x & z) | (y & z);
}

// `sha1rnds4`: the four rounds, each taking one word of `we` from the top lane down.
x86_sha1_rounds :: (abcd: u32x4, we: u32x4, function: int) -> u32x4 {
    constants := u32.[0x5a827999, 0x6ed9eba1, 0x8f1bbcdc, 0xca62c1d6];
    k := constants[function];
    a := abcd.lanes[3];
    b := abcd.lanes[2];
    c := abcd.lanes[1];
    d := abcd.lanes[0];
    e: u32;

    for round: 0..3 {
        w := we.lanes[3 - round];
        mix: u32;

        if function == 0 mix = choose32(b, c, d);
        else if function == 2 mix = majority32(b, c, d);
        else mix = parity32(b, c, d);

        // The first word has E added already (`sha1nexte`).
        t := rotate_left32(a, 5) + mix + w + k + e;

        e = d;
        d = c;
        c = rotate_left32(b, 30);
        b = a;
        a = t;
    }

    out: u32x4;

    out.lanes = .[d, c, b, a];

    return out;
}

x86_sha256_rounds2 :: (cdgh: u32x4, abef: u32x4, wk: u32x4) -> u32x4 {
    a := abef.lanes[3];
    b := abef.lanes[2];
    c := cdgh.lanes[3];
    d := cdgh.lanes[2];
    e := abef.lanes[1];
    f := abef.lanes[0];
    g := cdgh.lanes[1];
    h := cdgh.lanes[0];

    for round: 0..1 {
        t1 := h + big_sigma1_32(e) + choose32(e, f, g) + wk.lanes[round];
        t2 := big_sigma0_32(a) + majority32(a, b, c);

        h = g;
        g = f;
        f = e;
        e = d + t1;
        d = c;
        c = b;
        b = a;
        a = t1 + t2;
    }

    out: u32x4;

    out.lanes = .[f, e, b, a];

    return out;
}

// `sha1c`, `sha1p` and `sha1m`: four rounds with the choose (0), parity (1) or majority (2)
// function.
arm_sha1_rounds :: (abcd: u32x4, e: u32, wk: u32x4, function: int) -> u32x4 {
    x := abcd.lanes;
    y := e;

    for round: 0..3 {
        mix: u32;

        if function == 0 mix = choose32(x[1], x[2], x[3]);
        else if function == 2 mix = majority32(x[1], x[2], x[3]);
        else mix = parity32(x[1], x[2], x[3]);

        y += rotate_left32(x[0], 5) + mix + wk.lanes[round];
        x[1] = rotate_left32(x[1], 30);

        carried := x[3];

        x[3] = x[2];
        x[2] = x[1];
        x[1] = x[0];
        x[0] = y;
        y = carried;
    }

    out: u32x4;

    out.lanes = x;

    return out;
}

// `sha256h` (`first`) and `sha256h2`: four rounds on `abcd` and `efgh`, giving the new `abcd` or
// the new `efgh`.
arm_sha256_rounds :: (abcd: u32x4, efgh: u32x4, wk: u32x4, first: bool) -> u32x4 {
    x := abcd.lanes;
    y := efgh.lanes;

    for round: 0..3 {
        t := y[3] + big_sigma1_32(y[0]) + choose32(y[0], y[1], y[2]) + wk.lanes[round];

        x[3] += t;
        y[3] = t + big_sigma0_32(x[0]) + majority32(x[0], x[1], x[2]);

        // Rotate the eight words, lane 7 (`y[3]`) into lane 0.
        carried_x := x[3];
        carried_y := y[3];

        x[3] = x[2];
        x[2] = x[1];
        x[1] = x[0];
        x[0] = carried_y;
        y[3] = y[2];
        y[2] = y[1];
        y[1] = y[0];
        y[0] = carried_x;
    }

    out: u32x4;

    out.lanes = ifx first then x else y;

    return out;
}
