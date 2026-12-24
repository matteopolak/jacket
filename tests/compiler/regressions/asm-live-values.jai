// test: only(.X64, .ARM64, reason = "`#asm` of these two CPUs")
// Values the compiler keeps in registers around an `#asm` block are unchanged by it, whatever
// registers of each class the block takes: the registers a procedure has to give back, on either CPU.
// Ours: the block planner and each backend save what a block overwrites.
#import "Basic";
using SIMD :: #import "Extensions/SIMD";

libc :: #system_library "libc";
qsort :: (base: *void, count: u64, size: u64, compare: (*void, *void) -> s32 #c_call) #foreign libc;

// C holds values of its own in the registers it is promised, across this call into the block.
by_value :: (a: *void, b: *void) -> s32 #c_call {
    push_context {
        overwrite();
    }

    x, y := (cast(*s32) a).*, (cast(*s32) b).*;

    return cast(s32) (x > y) - cast(s32) (x < y);
}

ints: [16] u64;
floats: [16] float64;
failures := 0;

check :: (what: string, ok: bool) {
    if ok return;

    print("FAIL %\n", what);
    failures += 1;
}

#if CPU == .X64 {
    overwrite :: () {
        #asm {
            g0: gpr === 12; mov g0, -1;
            g1: gpr === 13; mov g1, -1;
            g2: gpr === 14; mov g2, -1;
            g3: gpr === 15; mov g3, -1;
            g4: gpr === si; mov g4, -1;
            g5: gpr === di; mov g5, -1;
            g6: gpr === 8; mov g6, -1;
            g7: gpr === 9; mov g7, -1;
            g8: gpr === 10; mov g8, -1;
            g9: gpr === 11; mov g9, -1;
            x6: vec === 6; pcmpeqd x6, x6;
            x7: vec === 7; pcmpeqd x7, x7;
            x8: vec === 8; pcmpeqd x8, x8;
            x9: vec === 9; pcmpeqd x9, x9;
            x10: vec === 10; pcmpeqd x10, x10;
            x11: vec === 11; pcmpeqd x11, x11;
            x12: vec === 12; pcmpeqd x12, x12;
            x13: vec === 13; pcmpeqd x13, x13;
            x14: vec === 14; pcmpeqd x14, x14;
            x15: vec === 15; pcmpeqd x15, x15;
        }

        #asm {
            movq m0:, m0;
            pcmpeqd m0, m0;
            emms;
        }

        // The upper halves and the mask registers, which only some processors have.
        if cpu_features().avx2 {
            #asm AVX2 {
                y: vec === 6;
                vpcmpeqd.y y, y, y;
            }
        }

        if cpu_features().avx512 {
            #asm AVX512F {
                k: omr;
                kxnorw k, k, k;
            }
        }
    }
} else #if CPU == .ARM64 {
    overwrite :: () {
        #asm ARM64 {
            t0: gpr; mov t0, 1;
            t1: gpr; mov t1, 2;
            t2: gpr; mov t2, 3;
            t3: gpr; mov t3, 4;
            t4: gpr; mov t4, 5;
            t5: gpr; mov t5, 6;
            t6: gpr; mov t6, 7;
            t7: gpr; mov t7, 8;
            t8: gpr; mov t8, 9;
            t9: gpr; mov t9, 10;
            t10: gpr; mov t10, 11;
            t11: gpr; mov t11, 12;
            t12: gpr; mov t12, 13;
            t13: gpr; mov t13, 14;
            t14: gpr; mov t14, 15;
            t15: gpr; mov t15, 16;
            t16: gpr; mov t16, 17;
            t17: gpr; mov t17, 18;
            t18: gpr; mov t18, 19;
            t19: gpr; mov t19, 20;
            t20: gpr; mov t20, 21;
            t21: gpr; mov t21, 22;
            t22: gpr; mov t22, 23;
            t23: gpr; mov t23, 24;
            w0: vec; movi.16b w0, 255;
            w1: vec; movi.16b w1, 255;
            w2: vec; movi.16b w2, 255;
            w3: vec; movi.16b w3, 255;
            w4: vec; movi.16b w4, 255;
            w5: vec; movi.16b w5, 255;
            w6: vec; movi.16b w6, 255;
            w7: vec; movi.16b w7, 255;
            w8: vec; movi.16b w8, 255;
            w9: vec; movi.16b w9, 255;
            w10: vec; movi.16b w10, 255;
            w11: vec; movi.16b w11, 255;
            w12: vec; movi.16b w12, 255;
            w13: vec; movi.16b w13, 255;
            w14: vec; movi.16b w14, 255;
            w15: vec; movi.16b w15, 255;
            w16: vec; movi.16b w16, 255;
            w17: vec; movi.16b w17, 255;
            w18: vec; movi.16b w18, 255;
            w19: vec; movi.16b w19, 255;
            w20: vec; movi.16b w20, 255;
            w21: vec; movi.16b w21, 255;
            w22: vec; movi.16b w22, 255;
            w23: vec; movi.16b w23, 255;
            add t0, t0, t1;
            add t0, t0, t2;
            add t0, t0, t3;
            add t0, t0, t4;
            add t0, t0, t5;
            add t0, t0, t6;
            add t0, t0, t7;
            add t0, t0, t8;
            add t0, t0, t9;
            add t0, t0, t10;
            add t0, t0, t11;
            add t0, t0, t12;
            add t0, t0, t13;
            add t0, t0, t14;
            add t0, t0, t15;
            add t0, t0, t16;
            add t0, t0, t17;
            add t0, t0, t18;
            add t0, t0, t19;
            add t0, t0, t20;
            add t0, t0, t21;
            add t0, t0, t22;
            add t0, t0, t23;
            eor.16b w0, w0, w1;
            eor.16b w0, w0, w2;
            eor.16b w0, w0, w3;
            eor.16b w0, w0, w4;
            eor.16b w0, w0, w5;
            eor.16b w0, w0, w6;
            eor.16b w0, w0, w7;
            eor.16b w0, w0, w8;
            eor.16b w0, w0, w9;
            eor.16b w0, w0, w10;
            eor.16b w0, w0, w11;
            eor.16b w0, w0, w12;
            eor.16b w0, w0, w13;
            eor.16b w0, w0, w14;
            eor.16b w0, w0, w15;
            eor.16b w0, w0, w16;
            eor.16b w0, w0, w17;
            eor.16b w0, w0, w18;
            eor.16b w0, w0, w19;
            eor.16b w0, w0, w20;
            eor.16b w0, w0, w21;
            eor.16b w0, w0, w22;
            eor.16b w0, w0, w23;
        }
    }
}

// Loads every value, forgets where it came from, runs the block in the middle and reads them all.
round :: (seed: u64) {
    for *ints it.* = seed * cast(u64) (it_index + 1) + cast(u64) it_index;
    for *floats it.* = cast(float64) (seed * cast(u64) (it_index + 3)) + 0.5;

    n0 := ints[0];
    n1 := ints[1];
    n2 := ints[2];
    n3 := ints[3];
    n4 := ints[4];
    n5 := ints[5];
    n6 := ints[6];
    n7 := ints[7];
    n8 := ints[8];
    n9 := ints[9];
    n10 := ints[10];
    n11 := ints[11];
    n12 := ints[12];
    n13 := ints[13];
    n14 := ints[14];
    n15 := ints[15];
    f0 := floats[0];
    f1 := floats[1];
    f2 := floats[2];
    f3 := floats[3];
    f4 := floats[4];
    f5 := floats[5];
    f6 := floats[6];
    f7 := floats[7];
    f8 := floats[8];
    f9 := floats[9];
    f10 := floats[10];
    f11 := floats[11];
    f12 := floats[12];
    f13 := floats[13];
    f14 := floats[14];
    f15 := floats[15];

    memset(ints.data, 0, size_of(type_of(ints)));
    memset(floats.data, 0, size_of(type_of(floats)));
    overwrite();

    check("integer 0", n0 == seed);
    check("integer 1", n1 == seed * 2 + 1);
    check("integer 2", n2 == seed * 3 + 2);
    check("integer 3", n3 == seed * 4 + 3);
    check("integer 4", n4 == seed * 5 + 4);
    check("integer 5", n5 == seed * 6 + 5);
    check("integer 6", n6 == seed * 7 + 6);
    check("integer 7", n7 == seed * 8 + 7);
    check("integer 8", n8 == seed * 9 + 8);
    check("integer 9", n9 == seed * 10 + 9);
    check("integer 10", n10 == seed * 11 + 10);
    check("integer 11", n11 == seed * 12 + 11);
    check("integer 12", n12 == seed * 13 + 12);
    check("integer 13", n13 == seed * 14 + 13);
    check("integer 14", n14 == seed * 15 + 14);
    check("integer 15", n15 == seed * 16 + 15);
    check("float 0", f0 == cast(float64) (seed * 3) + 0.5);
    check("float 1", f1 == cast(float64) (seed * 4) + 0.5);
    check("float 2", f2 == cast(float64) (seed * 5) + 0.5);
    check("float 3", f3 == cast(float64) (seed * 6) + 0.5);
    check("float 4", f4 == cast(float64) (seed * 7) + 0.5);
    check("float 5", f5 == cast(float64) (seed * 8) + 0.5);
    check("float 6", f6 == cast(float64) (seed * 9) + 0.5);
    check("float 7", f7 == cast(float64) (seed * 10) + 0.5);
    check("float 8", f8 == cast(float64) (seed * 11) + 0.5);
    check("float 9", f9 == cast(float64) (seed * 12) + 0.5);
    check("float 10", f10 == cast(float64) (seed * 13) + 0.5);
    check("float 11", f11 == cast(float64) (seed * 14) + 0.5);
    check("float 12", f12 == cast(float64) (seed * 15) + 0.5);
    check("float 13", f13 == cast(float64) (seed * 16) + 0.5);
    check("float 14", f14 == cast(float64) (seed * 17) + 0.5);
    check("float 15", f15 == cast(float64) (seed * 18) + 0.5);
}

main :: () {
    for seed: 1..50 round(cast(u64) seed);

    numbers: [64] s32;
    for *numbers it.* = cast(s32) ((it_index * 37 + 11) & 63);

    qsort(numbers.data, numbers.count, size_of(s32), by_value);
    for numbers check("sorted by C", it == it_index);

    if failures == 0 print("ok\n");
}
