// Cites: [@spec-arm-arm, CSEL]
// `#asm ARM64`: compile time computes each instruction and an arm64 build runs it; both must give
// the same values.
#import "Basic";

#if CPU == .ARM64 {
    integers :: () {
        a: u64 = 40;
        b: u64 = 2;
        sum: u64 = ---;
        difference: u64 = ---;

        #asm ARM64 {
            add sum, a, b;
            sub difference, a, b;
        }

        assert(sum == 42 && difference == 38, "add and sub");
        // A 32-bit variable makes the operation 32 bits wide, and `.w` says so outright.
        narrow: u32 = 0xffff_ffff;
        wide: u64 = 0x1_0000_0001;

        #asm ARM64 {
            add narrow, narrow, 2;
            add.w wide, wide, wide;
        }

        assert(narrow == 1 && wide == 2, "32-bit operations");
        shifted: u64 = ---;
        flag: u64 = ---;
        picked: u64 = ---;

        #asm ARM64 {
            add shifted, b, b, lsl 4;
            cmp a, b;
            cset flag, hi;
            csel picked, a, b, lo;
        }

        assert(shifted == 34 && flag == 1 && picked == 2, "shift and conditions");
        low: u64 = 0xffff_ffff_ffff_ffff;
        high: u64 = 1;

        #asm ARM64 {
            adds low, low, 1;
            adc high, high, high;
        }

        assert(low == 0 && high == 3, "carry");
        quotient: s64 = ---;
        product: s64 = -6;
        three: s64 = 3;

        #asm ARM64 {
            sdiv quotient, product, three;
            mul product, product, three;
        }

        assert(quotient == -2 && product == -18, "divide and multiply");
        constant: u64 = ---;
        bits: u64 = ---;

        #asm ARM64 {
            mov constant, 0x1_0000;
            rbit bits, constant;
        }

        assert(constant == 0x1_0000 && bits == 0x0000_8000_0000_0000, "mov and rbit");
    }

    memory :: () {
        items := u64.[10, 20, 30, 40];
        base := items.data;
        at: s64 = 2;
        first: u64 = ---;
        indexed: u64 = ---;
        offset: u64 = ---;

        #asm ARM64 {
            // Hints and barriers change no value.
            prfm pldl1keep, [base + 8];
            dmb ish;
            ldr first, [base];
            ldr indexed, [base + at*8];
            ldr offset, [base + 24];
            str offset, [base];
        }

        assert(first == 10 && indexed == 30 && offset == 40 && items[0] == 40, "loads and a store");
        byte: u8 = ---;
        signed: s64 = ---;
        values := u8.[200, 1];
        p := values.data;

        #asm ARM64 {
            ldrb.w byte, [p];
            ldrsb signed, [p];
        }

        assert(byte == 200 && signed == -56, "byte loads");
        counter: u64 = 5;
        cell := *counter;
        old: u64 = ---;
        one: u64 = 1;

        #asm ARM64, LSE { ldadd one, old, [cell]; }
        assert(old == 5 && counter == 6, "atomic add");
    }

    vectors :: () {
        a := u32.[1, 2, 3, 4];
        b := u32.[10, 20, 30, 40];
        out: [4] u32;
        pa := a.data;
        pb := b.data;
        po := out.data;
        total: u32 = ---;

        #asm ARM64 {
            ldr.q x:, [pa];
            ldr.q y:, [pb];
            add.4s z:, x, y;
            str.q z, [po];
            addv.4s t:, z;
            umov.s total, t, 0;
        }

        assert(out[0] == 11 && out[3] == 44 && total == 110, "vector add");
        // An array of the register's size is the register.
        halves: [8] u16;

        #asm ARM64 {
            movi.8h halves, 7;
            add.8h halves, halves, halves;
        }

        assert(halves[0] == 14 && halves[7] == 14, "array as a register");
        f := float32.[1.5, 2.5, -3, 4];
        g: [4] float32;

        #asm ARM64 {
            fadd.4s g, f, f;
        }

        assert(g[0] == 3 && g[2] == -6, "float vector");
    }

    // Enough variables to take the registers a procedure preserves for its caller, which hold the
    // caller's own values here.
    pressure :: () {
        a: u64 = 1;
        b: u64 = 2;
        c: u64 = 3;
        d: u64 = 4;
        e: u64 = 5;
        f: u64 = 6;
        g: u64 = 7;
        h: u64 = 8;
        i: u64 = 9;
        j: u64 = 10;
        k: u64 = 11;
        l: u64 = 12;
        m: u64 = 13;
        n: u64 = 14;
        o: u64 = 15;
        p: u64 = 16;
        q: u64 = 17;
        r: u64 = 18;
        s: u64 = 19;
        t: u64 = 20;

        #asm ARM64 {
            add a, a, 1;
            add b, b, 1;
            add c, c, 1;
            add d, d, 1;
            add e, e, 1;
            add f, f, 1;
            add g, g, 1;
            add h, h, 1;
            add i, i, 1;
            add j, j, 1;
            add k, k, 1;
            add l, l, 1;
            add m, m, 1;
            add n, n, 1;
            add o, o, 1;
            add p, p, 1;
            add q, q, 1;
            add r, r, 1;
            add s, s, 1;
            add t, t, 1;
        }

        assert(a + b + c + d + e + f + g + h + i + j + k + l + m + n + o + p + q + r + s + t == 230, "20 integers");
        v0: [2] u64 = .[0, 0];
        v1: [2] u64 = .[1, 1];
        v2: [2] u64 = .[2, 2];
        v3: [2] u64 = .[3, 3];
        v4: [2] u64 = .[4, 4];
        v5: [2] u64 = .[5, 5];
        v6: [2] u64 = .[6, 6];
        v7: [2] u64 = .[7, 7];
        v8: [2] u64 = .[8, 8];
        v9: [2] u64 = .[9, 9];
        v10: [2] u64 = .[10, 10];
        v11: [2] u64 = .[11, 11];
        v12: [2] u64 = .[12, 12];
        v13: [2] u64 = .[13, 13];
        v14: [2] u64 = .[14, 14];
        v15: [2] u64 = .[15, 15];
        v16: [2] u64 = .[16, 16];
        v17: [2] u64 = .[17, 17];
        v18: [2] u64 = .[18, 18];
        v19: [2] u64 = .[19, 19];

        #asm ARM64 {
            add.2d v0, v0, v0;
            add.2d v1, v1, v1;
            add.2d v2, v2, v2;
            add.2d v3, v3, v3;
            add.2d v4, v4, v4;
            add.2d v5, v5, v5;
            add.2d v6, v6, v6;
            add.2d v7, v7, v7;
            add.2d v8, v8, v8;
            add.2d v9, v9, v9;
            add.2d v10, v10, v10;
            add.2d v11, v11, v11;
            add.2d v12, v12, v12;
            add.2d v13, v13, v13;
            add.2d v14, v14, v14;
            add.2d v15, v15, v15;
            add.2d v16, v16, v16;
            add.2d v17, v17, v17;
            add.2d v18, v18, v18;
            add.2d v19, v19, v19;
        }

        assert(v0[1] + v1[1] + v2[1] + v3[1] + v4[1] + v5[1] + v6[1] + v7[1] + v8[1] + v9[1] + v10[1] + v11[1] + v12[1] + v13[1] + v14[1] + v15[1] + v16[1] + v17[1] + v18[1] + v19[1] == 380, "20 vectors");
    }

    checksums :: () {
        // The check value of CRC-32 and CRC-32C for "123456789".
        text := "123456789";
        crc: u32 = 0xffff_ffff;
        castagnoli: u32 = 0xffff_ffff;

        for 0..text.count - 1 {
            byte := cast(u32) text[it];

            #asm ARM64, CRC32 {
                crc32b crc, crc, byte;
                crc32cb castagnoli, castagnoli, byte;
            }
        }

        assert(~crc == 0xcbf43926 && ~castagnoli == 0xe3069283, "crc32");
        factors := u64.[0xffff_ffff_ffff_ffff, 3];
        in := factors.data;
        product: [2] u64;
        out := product.data;

        #asm ARM64, PMULL {
            ldr.d left:, [in];
            ldr.d right:, [in + 8];
            pmull.1d wide:, left, right;
            str.q wide, [out];
        }

        assert(product[0] == 1 && product[1] == 1, "carry-less multiply");
    }

    all :: () {
        integers();
        memory();
        vectors();
        checksums();
        keep := 100;
        scale := 0.5;

        for 1..10 {
            pressure();
            keep += it;
            scale *= 2;
        }

        assert(keep == 155 && scale == 512, "the caller's registers");
    }

    #run all();
}

main :: () {
    #if CPU == .ARM64 all();
    print("ok\n");
}
