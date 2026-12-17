// test: only(.LINUX,.MACOS,.WINDOWS)
// `+`, `*`, the comparisons and the shifts on U128: sums and products that wrap, ordering by the high half first, and counts across the 64-bit boundary.
#import "Basic";

check_mul :: (a: U128, b: U128, product: U128) {
    assert(a * b == product);
}

check_order :: (smaller: U128, larger: U128) {
    assert(smaller < larger);
    assert(smaller <= larger);
    assert(larger > smaller);
    assert(larger >= smaller);
    assert(!(larger < smaller));
    assert(!(larger <= smaller));
    assert(!(smaller > larger));
    assert(!(smaller >= larger));
    assert(smaller != larger);
}

main :: () {
    check_mul(U128.{ 0x6, 0x0 }, U128.{ 0x7, 0x0 }, U128.{ 0x2a, 0x0 });
    check_mul(U128.{ 0xffffffffffffffff, 0x0 }, U128.{ 0xffffffffffffffff, 0x0 }, U128.{ 0x1, 0xfffffffffffffffe });
    check_mul(U128.{ 0x0, 0x1 }, U128.{ 0xffffffffffffffff, 0x0 }, U128.{ 0x0, 0xffffffffffffffff });
    check_mul(U128.{ 0x0, 0x8000000000000000 }, U128.{ 0x2, 0x0 }, U128.{ 0x0, 0x0 });
    check_mul(U128.{ 0x6c845af5633f, 0x0 }, U128.{ 0x6c845af5633f, 0x0 }, U128.{ 0xf91cf5f7690fc981, 0x2dfff12c });
    check_mul(U128.{ 0xffffffffffffffff, 0xffffffffffffffff }, U128.{ 0xffffffffffffffff, 0xffffffffffffffff }, U128.{ 0x1, 0x0 });
    check_mul(U128.{ 0x123456789abcdef, 0xfedcba987654321 }, U128.{ 0x1234567, 0x0 }, U128.{ 0xdb97530ec94e4629, 0x2468acf135a32ad });

    assert(U128.{ 0xffffffffffffffff, 0x0 } + U128.{ 0x1, 0x0 } == U128.{ 0x0, 0x1 });
    assert(U128.{ 0xffffffffffffffff, 0xffffffffffffffff } + U128.{ 0x2, 0x0 } == U128.{ 0x1, 0x0 });
    assert(U128.{ 0x1, 0x2 } + U128.{ 0x3, 0x4 } == U128.{ 0x4, 0x6 });

    check_order(U128.{ 0x0, 0x0 }, U128.{ 0x1, 0x0 });
    check_order(U128.{ 0xffffffffffffffff, 0x0 }, U128.{ 0x0, 0x1 });
    check_order(U128.{ 0xffffffffffffffff, 0x7fffffffffffffff }, U128.{ 0x0, 0x8000000000000000 });
    check_order(U128.{ 0x5, 0x8000000000000000 }, U128.{ 0x4, 0xffffffffffffffff });
    assert(U128.{ 0x3, 0x4 } == U128.{ 0x3, 0x4 });
    assert(U128.{ 0x3, 0x4 } <= U128.{ 0x3, 0x4 });
    assert(U128.{ 0x3, 0x4 } >= U128.{ 0x3, 0x4 });
    assert(!(U128.{ 0x3, 0x4 } < U128.{ 0x3, 0x4 }));
    assert(!(U128.{ 0x3, 0x4 } > U128.{ 0x3, 0x4 }));

    one := U128.{ 0x1, 0x0 };

    assert(one << 0 == one);
    assert(one << 64 == U128.{ 0x0, 0x1 });
    assert(one << 100 == U128.{ 0x0, 0x1000000000 });
    assert(one << 127 == U128.{ 0x0, 0x8000000000000000 });
    assert(U128.{ 0x8000000000000001, 0x1 } << 1 == U128.{ 0x2, 0x3 });

    top := U128.{ 0x0, 0x8000000000000000 };

    assert(top >> 0 == top);
    assert(top >> 127 == one);
    assert(top >> 64 == U128.{ 0x8000000000000000, 0x0 });
    assert(U128.{ 0x2, 0x3 } >> 1 == U128.{ 0x8000000000000001, 0x1 });

    count: u8 = 65;

    assert(one << count == U128.{ 0x0, 0x2 });
    assert(top >> count == U128.{ 0x4000000000000000, 0x0 });

    b := one;
    b <<= 3;
    assert(b == U128.{ 0x8, 0x0 });
    b >>= 2;
    assert(b == U128.{ 0x2, 0x0 });

    print("ok\n");
}

// Cites: [@bhattaraiashish/pixl, modules/Raddbg/example.jai:63]
//= stdout
//| ok
