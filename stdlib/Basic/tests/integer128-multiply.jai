// test: only(.LINUX,.MACOS,.WINDOWS)
// `*`, unary `-`, `<<` and `>>` on S128: products that wrap, negation of the smallest value, left shifts across the 64-bit boundary, and right shifts that keep the sign.
#import "Basic";

check_mul :: (a: S128, b: S128, product: S128) {
    assert(a * b == product);
}

check_neg :: (a: S128, negated: S128) {
    assert(-a == negated);
}

check_shr :: (a: S128, count: s64, shifted: S128) {
    assert(a >> count == shifted);

    b := a;
    b >>= count;
    assert(b == shifted);
}

check_shl :: (a: S128, count: s64, shifted: S128) {
    assert(a << count == shifted);

    b := a;
    b <<= count;
    assert(b == shifted);
}

main :: () {
    check_mul(S128.{ 0x6, 0 }, S128.{ 0x7, 0 }, S128.{ 0x2a, 0 });
    check_mul(S128.{ 0xfffffffffffffffa, -1 }, S128.{ 0x7, 0 }, S128.{ 0xffffffffffffffd6, -1 });
    check_mul(S128.{ 0xfffffffffffffffa, -1 }, S128.{ 0xfffffffffffffff9, -1 }, S128.{ 0x2a, 0 });
    check_mul(S128.{ 0x0, 1 }, S128.{ 0xffffffffffffffff, 0 }, S128.{ 0x0, -1 });
    check_mul(S128.{ 0x0, 68719476736 }, S128.{ 0x40000000, 0 }, S128.{ 0x0, 0 });
    check_mul(S128.{ 0x8000000000000000, -1 }, S128.{ 0x8000000000000000, 0 }, S128.{ 0x0, -4611686018427387904 });
    check_mul(S128.{ 0xffffffffffffffff, 9223372036854775807 }, S128.{ 0x2, 0 }, S128.{ 0xfffffffffffffffe, -1 });
    check_mul(S128.{ 0x6c845af5633f, 0 }, S128.{ 0x6c845af5633f, 0 }, S128.{ 0xf91cf5f7690fc981, 771748140 });
    check_neg(S128.{ 0x0, 0 }, S128.{ 0x0, 0 });
    check_neg(S128.{ 0x5, 0 }, S128.{ 0xfffffffffffffffb, -1 });
    check_neg(S128.{ 0xfffffffffffffffb, -1 }, S128.{ 0x5, 0 });
    check_neg(S128.{ 0x0, 1 }, S128.{ 0x0, -1 });
    check_neg(S128.{ 0x0, -9223372036854775808 }, S128.{ 0x0, -9223372036854775808 });
    check_shl(S128.{ 0x1, 0 }, 0, S128.{ 0x1, 0 });
    check_shl(S128.{ 0x1, 0 }, 63, S128.{ 0x8000000000000000, 0 });
    check_shl(S128.{ 0x1, 0 }, 64, S128.{ 0x0, 1 });
    check_shl(S128.{ 0x1, 0 }, 127, S128.{ 0x0, -9223372036854775808 });
    check_shl(S128.{ 0x8000000000000001, 0x1 }, 1, S128.{ 0x2, 0x3 });
    check_shl(S128.{ 0xffffffffffffffff, -1 }, 4, S128.{ 0xfffffffffffffff0, -1 });
    check_shr(S128.{ 0x1, 0 }, 1, S128.{ 0x0, 0 });
    check_shr(S128.{ 0x0, 1 }, 1, S128.{ 0x8000000000000000, 0 });
    check_shr(S128.{ 0x0, 1 }, 64, S128.{ 0x1, 0 });
    check_shr(S128.{ 0xfffffffffffffff8, -1 }, 1, S128.{ 0xfffffffffffffffc, -1 });
    check_shr(S128.{ 0x0, -9223372036854775808 }, 127, S128.{ 0xffffffffffffffff, -1 });
    check_shr(S128.{ 0x5, 68719476736 }, 3, S128.{ 0x0, 8589934592 });
    print("ok\n");
}

// Cites: [@fda0/mati-engine, mati.jai:482]
//= stdout
//| ok
