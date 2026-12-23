// Checks the rules of docs/spec/expressions/bit-operators.md.
#import "Basic";
#import "Math";
#import "Compiler";

shift_left :: (value: u64, amount: u64) -> u64 {
    return value << amount;
}

shift_right_small :: (value: u32, amount: u32) -> u32 {
    return value >> amount;
}

is_logical :: (code: Code) -> bool #compile_time {
    root := cast(*Code_Binary_Operator) compiler_get_nodes(code);
    return (root.flags & .SHIFT_MARKED_AS_LOGICAL) != 0;
}

// The code is rebuilt from its records, which have to keep the modifier.
rebuilt :: (code: Code) -> Code #compile_time {
    return compiler_get_code(compiler_get_nodes(code));
}

show :: (code: Code) #expand {
    copy :: #run rebuilt(code);
    #insert copy;
}

main :: () {
    // Bitwise operators: AND, OR and XOR accept booleans as well as integers.
    t := true;
    f := false;

    assert((t & f) == false && (t | f) == true && (t ^ f) == true && (t ^ t) == false);
    assert((0b1100 & 0b1010) == 0b1000 && (0b1100 | 0b1010) == 0b1110 && (0b1100 ^ 0b1010) == 0b0110);

    // Bitwise NOT shares the precedence of unary negation: it binds tighter than a binary operator.
    mask: u8 = 0x0f;

    assert(~mask + 1 == 0xf1);

    // Shift and rotate: `<<` and `>>` shift, `<<<` and `>>>` rotate.
    assert(1 << 4 == 16 && 256 >> 4 == 16);
    byte: u8 = 0b1001_0001;

    assert(byte <<< 1 == 0b0010_0011 && byte >>> 1 == 0b1100_1000);
    word: u32 = 0x8000_0001;

    assert(word <<< 4 == 0x0000_0018 && word >>> 4 == 0x1800_0000);

    // A shift amount at least the word size gives a defined result.
    one: u64 = 1;
    amount: u64 = 64;

    assert(shift_left(one, amount) == 0 && shift_left(one, 70) == 0);
    assert(shift_right_small(0xff, 3) == 0x1f);

    // Right shifts: a signed value copies its sign bit, `,logical` shifts in zeros.
    negative: s32 = -16;

    assert(negative >> 2 == -4);
    assert(negative >>,logical 28 == 0xf);
    #assert (cast(s32) -16) >>,logical 28 == 0xf;
    #assert (cast(s32) -16) >>,logical 0 == -16;
    all_ones: s32 = -1;
    all_ones >>=,logical 1;
    assert(all_ones == 0x7fff_ffff);

    // A count of at least the width leaves nothing, and the modifier reaches metaprograms.
    wide := 32;

    assert(negative >>,logical wide == 0);
    #assert is_logical(#code a >>,logical 1) && !is_logical(#code a >> 1);
    show(#code assert(negative >>,logical 28 == 0xf));

    // COMPILER: `,small` on a shift does not parse yet: `assert(base <<,small variable == 48);`.
    unsigned: u32 = 0x8000_0000;

    assert(unsigned >> 31 == 1);

    plain: s32 = -8;
    plain >>= 1;
    assert(plain == -4);
    plain <<= 2;
    assert(plain == -16);

    // Shift amounts: a constant needs no modifier and a variable amount is accepted.
    base: u32 = 3;
    variable: u32 = 4;

    assert(base << 2 == 12 && base << variable == 48);

    // Compound bitwise assignments.
    flags: u8 = 0b0101;
    flags |= 0b1000;
    flags &= 0b1110;
    flags ^= 0b0011;
    assert(flags == 0b1111);

    // Swizzling: a vector's components can be grouped by name.
    v := Vector3.{ 1, 2, 3 };
    xy := v.xy;
    yz := v.yz;

    assert(xy.x == 1 && xy.y == 2 && yz.x == 2 && yz.y == 3);
}
