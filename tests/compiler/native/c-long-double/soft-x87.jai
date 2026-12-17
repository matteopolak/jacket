// Ours: the soft-float long double routines give the same result bits as the x87 unit
// x87 `long double` operations on edge values (zeros, denormals, the extremes, infinities, NaNs,
// ties) and on pseudo-random bit patterns, printed as hashes of the result bits. An LLVM build
// computes them on the x87; a Cranelift build calls the soft-numbers routines, so the two must
// print the same text (crates/jaic-cli/tests/native/soft_long_double.rs compares them on x86-64).
#import "Basic";

Long_Double :: #jaic_type long_double;

Bits :: struct {
    significand: u64;
    sign_exponent: u16;
}

random_state: u64 = 0x9e37_79b9_7f4a_7c15;

xorshift :: () -> u64 {
    random_state ^= random_state << 13;
    random_state ^= random_state >> 7;
    random_state ^= random_state << 17;
    return random_state;
}

make_value :: (sign_exponent: u16, significand: u64) -> Long_Double {
    value: Long_Double = 0;
    bits := cast(*Bits) *value;
    bits.significand = significand;
    bits.sign_exponent = sign_exponent;

    return value;
}

// The ten significant bytes of `x`, folded into `hash`.
fold :: (hash: u64, x: Long_Double) -> u64 {
    copy := x;
    bits := cast(*Bits) *copy;

    hash = (hash ^ bits.significand) * 0x100_0000_01b3;
    hash = (hash ^ cast(u64) bits.sign_exponent) * 0x100_0000_01b3;

    return hash;
}

fold_integer :: (hash: u64, v: u64) -> u64 {
    return (hash ^ v) * 0x100_0000_01b3;
}

OFFSET: u64 : 0xcbf2_9ce4_8422_2325;

// Every operation on `a` and `b`, one hash per operation.
Row :: struct {
    add: u64 = OFFSET;
    subtract: u64 = OFFSET;
    multiply: u64 = OFFSET;
    divide: u64 = OFFSET;
    compare: u64 = OFFSET;
    unary: u64 = OFFSET;
}

apply :: (row: *Row, a: Long_Double, b: Long_Double) {
    row.add = fold(row.add, a + b);
    row.subtract = fold(row.subtract, a - b);
    row.multiply = fold(row.multiply, a * b);
    row.divide = fold(row.divide, a / b);

    code: u64 = 0;
    if a < b code |= 1;
    if a <= b code |= 2;
    if a == b code |= 4;
    if a != b code |= 8;
    if a > b code |= 16;
    if a >= b code |= 32;

    row.compare = fold_integer(row.compare, code);
}

// Negation, the narrowing conversions, and the conversions to integers where the result is in range.
unary :: (row: *Row, a: Long_Double) {
    row.unary = fold(row.unary, -a);

    if a != a return;

    in_float64 := a > -1.0e300 && a < 1.0e300;
    in_float32 := a > -1.0e30 && a < 1.0e30;

    row.unary = fold_integer(row.unary, cast,no_check(u64) cast(float64) a);

    if in_float64 {
        converted: float64 = cast(float64) a;
        row.unary = fold_integer(row.unary, (cast(*u64) *converted).*);
    }

    if in_float32 {
        converted: float32 = cast(float32) a;
        row.unary = fold_integer(row.unary, cast(u64) (cast(*u32) *converted).*);
    }

    if a > -4.0e18 && a < 4.0e18 row.unary = fold_integer(row.unary, cast,no_check(u64) cast(s64) a);
    if a > -1.0 && a < 1.8e19 row.unary = fold_integer(row.unary, cast(u64) a);
}

show :: (label: string, row: Row) {
    print("% add % subtract % multiply % divide % compare % unary %\n", label, row.add, row.subtract, row.multiply, row.divide, row.compare, row.unary);
}

random_value :: () -> Long_Double {
    kind := xorshift() & 15;
    exponent: u16 = cast(u16) ((xorshift() >> 20) & 0x7fff);
    significand := xorshift();

    if kind < 3 exponent = cast(u16) (16383 + cast(s64) (xorshift() & 15) - 8); // near one: ties and cancellation
    else if kind == 3 exponent = 0; // denormals and zero
    else if kind == 4 exponent = 0x7ffe - cast(u16) (xorshift() & 3); // near overflow
    else if kind == 5 exponent = cast(u16) (xorshift() & 3); // near underflow

    // A normal value has its leading bit written out, a denormal does not.
    if exponent != 0 && exponent != 0x7fff significand |= 0x8000_0000_0000_0000;
    if exponent == 0 significand &= 0x7fff_ffff_ffff_ffff;

    if exponent == 0x7fff {
        significand |= 0x8000_0000_0000_0000;
        if kind == 6 significand = 0x8000_0000_0000_0000; // infinity
    }

    if (xorshift() & 1) != 0 exponent |= 0x8000;

    return make_value(exponent, significand);
}

main :: () {
    edges: [..] Long_Double;
    exponents := u16.[0, 1, 0x3ffe, 0x3fff, 0x4000, 0x7ffd, 0x7ffe, 0x7fff];
    significands := u64.[0, 1, 2, 0x4000_0000_0000_0000, 0x7fff_ffff_ffff_ffff, 0x8000_0000_0000_0000, 0x8000_0000_0000_0001, 0xbfff_ffff_ffff_ffff, 0xc000_0000_0000_0000, 0xffff_ffff_ffff_fffe, 0xffff_ffff_ffff_ffff];

    for e: exponents for s : significands {
        sig := s;
        if e == 0 sig &= 0x7fff_ffff_ffff_ffff;
        else sig |= 0x8000_0000_0000_0000;
        if e == 0x7fff && s == 0 sig = 0x8000_0000_0000_0000;

        array_add(*edges, make_value(e, sig));
        array_add(*edges, make_value(e | 0x8000, sig));
    }

    for a: edges {
        row: Row;

        unary(*row, a);
        for b: edges apply(*row, a, b);
        show("edge", row);
    }

    for chunk: 0..39 {
        row: Row;

        for 1..100 {
            a := random_value();
            b := random_value();

            unary(*row, a);
            apply(*row, a, b);
        }

        show("random", row);
    }

    // Integers and floats in, rounded to the 64 significand bits.
    row: Row;

    for n: s64.[0, 1, -1, 3, 0x7fff_ffff_ffff_ffff, -0x7fff_ffff_ffff_ffff - 1, 0x1234_5678_9abc_def0] {
        row.add = fold(row.add, cast(Long_Double) n);
        row.subtract = fold(row.subtract, cast(Long_Double) cast,no_check(u64) n);
    }

    for 1..1000 {
        r := xorshift();
        f := (cast(*float64) *r).*;

        if f == f {
            row.multiply = fold(row.multiply, cast(Long_Double) f);
            row.divide = fold(row.divide, cast(Long_Double) cast(float32) (r >> 32));
        }

        row.add = fold(row.add, cast(Long_Double) cast,no_check(s64) r);
        row.subtract = fold(row.subtract, cast(Long_Double) r);
    }

    show("convert", row);
}
