// Spec conformance: docs/language/intrinsics.md
#import "Basic";
#import "Bit_Operations";

// Declaration: `#intrinsic "name"` after the signature binds a procedure to an LLVM intrinsic.
// The interpreter cannot call a named LLVM intrinsic, so this one is declared and type-checked
// but not called; calling it is a native-only check.
reverse_bits :: (x: u64) -> u64 #intrinsic "llvm.bitreverse.i64";

// An intrinsic without a name is lowered by its own name.
sqrt :: (x: float64) -> float64 #intrinsic;

// Intrinsics take no implicit context, so a #c_call procedure may call them directly.
copy_without_context :: (dest: *void, source: *void, count: s64) #c_call {
    memcpy(dest, source, count);
}

popcnt_of :: (value: $T) -> T {
    result: T = ---;

    #asm {
        popcnt?T result, value;
    }

    return result;
}

main :: () {
    // Calls resolve like other procedure calls.
    assert(size_of(type_of(reverse_bits)) == size_of(*void));
    assert(sqrt(81.0) == 9.0);

    // Bit intrinsics are polymorphic over integer types.
    assert(popcount(cast(u8) 0b1011) == 3 && popcount(cast(u64) 0xFFFF) == 16);
    assert(bit_scan_forward(cast(u32) 0b1000) == 4 && bit_scan_forward(cast(u32) 0) == 0);
    assert(bit_scan_reverse(cast(u32) 0b1000) == 4 && bit_scan_reverse(cast(s16) -1) == 16);
    assert(byte_swap(cast(u32) 0x11223344) == 0x44332211);

    // Memory intrinsics: memset, memcpy and memcmp.
    a: [8] u8;
    b: [8] u8;

    memset(a.data, 7, 8);
    for a assert(it == 7);

    memcpy(b.data, a.data, 8);
    assert(memcmp(a.data, b.data, 8) == 0);
    memset(b.data, 0, 8);
    assert(memcmp(a.data, b.data, 8) > 0);
    assert(memcmp(b.data, a.data, 8) < 0);
    b[0] = 7;
    b[1] = 9;
    assert(memcmp(a.data, b.data, 8) < 0);
    assert(memcmp(a.data, b.data, 1) == 0);

    c: [4] u8;

    copy_without_context(c.data, a.data, 4);
    for c assert(it == 7);

    // They can also be used as procedure values.
    set_proc := memset;
    copy_proc := memcpy;
    cmp_proc := memcmp;
    d: [4] u8;

    set_proc(d.data, 3, 4);
    for d assert(it == 3);

    copy_proc(c.data, d.data, 2);
    assert(c[0] == 3 && c[1] == 3 && c[2] == 7);
    assert(cmp_proc(c.data, d.data, 2) == 0 && cmp_proc(c.data, d.data, 4) > 0);

    // Atomic operations: compare_and_swap writes the new value only if the old value still matches.
    x: s64 = 5;
    ok, old := compare_and_swap(*x, 5, 9);

    assert(ok && old == 5 && x == 9);
    ok, old = compare_and_swap(*x, 5, 1);
    assert(!ok && old == 9 && x == 9);

    small: u8 = 200;
    ok8, old8 := compare_and_swap(*small, 200, 7);

    assert(ok8 && old8 == 200 && small == 7);

    half: s16 = -3;
    ok16, old16 := compare_and_swap(*half, -3, 300);

    assert(ok16 && old16 == -3 && half == 300);

    word: u32 = 0xdead_beef;
    ok32, old32 := compare_and_swap(*word, 1, 2);

    assert(!ok32 && old32 == 0xdead_beef && word == 0xdead_beef);

    // Inline assembly: a block shares the enclosing scope; the compiler picks registers.
    #if CPU == .X64 {
        left: u32 = 6;
        right: u32 = 7;

        #asm {
            imul left, right;
        }

        assert(left == 42);

        bits_set: u32 = 0b1011_0110;
        counted: u32 = ---;

        #asm {
            popcnt.32 counted, bits_set;
        }

        assert(counted == 5);

        // Operand sizes: a dot and an integer gives the size.
        bits16: u16 = 0b1011;
        counted16: u16 = ---;

        #asm {
            popcnt.16 counted16, bits16;
        }

        assert(counted16 == 3);

        // `?` takes the size from a higher-level identifier: a type or a constant integer.
        assert(popcnt_of(cast(u32) 0b111) == 3);

        size :: 32;
        sum: u32 = 5;
        addend: u32 = 6;

        #asm {
            add?size sum, addend;
        }

        assert(sum == 11);

        // Registers: a block does not open a scope, so a register declared in one
        // block is visible to the next block.
        doubled: u64 = 0;

        #asm {
            mov.q scratch:, 5;
        }

        #asm {
            add.q scratch, scratch;
            mov.q doubled, scratch;
        }

        assert(doubled == 10);

        // Feature sets: flags after the directive.
        #asm AVX, AVX2 {
        }
    }
}
