// Checks the rules of docs/spec/expressions/bit-operators.md.
#import "Basic";
#import "Math";

shift_left :: (value: u64, amount: u64) -> u64 {
    return value << amount;
}

shift_right_small :: (value: u32, amount: u32) -> u32 {
    return value >> amount;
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
    // COMPILER: `,logical` on `>>` and `>>=` and `,small` on a shift do not parse yet. The checks would be
    //     assert(negative >>,logical 28 == 0xf);
    //     signed_value >>=,logical 1;  (-1 becomes 0x7fff_ffff)
    //     assert(base <<,small variable == 48);
    // so a signed value is shifted in its unsigned type here.
    assert((cast,no_check(u32) negative) >> 28 == 0xf);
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
