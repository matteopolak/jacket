// test: only(.LINUX,.MACOS,.WINDOWS)
// `/` and `%` on U128 and S128: unsigned quotients, signed quotients rounded toward zero, a remainder with the sign of the dividend, and the smallest S128 divided by -1 wrapping to itself.
#import "Basic";

check_u :: (a: U128, b: U128, q: U128, r: U128) {
    x := a / b;
    y := a % b;
    assert(x.low == q.low && x.high == q.high && y.low == r.low && y.high == r.high);
}

check_s :: (a: S128, b: S128, q: S128, r: S128) {
    assert(a / b == q && a % b == r);
}

main :: () {
    check_u(U128.{ 0x64, 0x0 }, U128.{ 0x7, 0x0 }, U128.{ 0xe, 0x0 }, U128.{ 0x2, 0x0 });
    check_u(U128.{ 0xffffffffffffffff, 0xffffffffffffffff }, U128.{ 0x2, 0x0 }, U128.{ 0xffffffffffffffff, 0x7fffffffffffffff }, U128.{ 0x1, 0x0 });
    check_u(U128.{ 0xffffffffffffffff, 0xffffffffffffffff }, U128.{ 0x0, 0x1 }, U128.{ 0xffffffffffffffff, 0x0 }, U128.{ 0xffffffffffffffff, 0x0 });
    check_u(U128.{ 0x0, 0x1 }, U128.{ 0x3, 0x0 }, U128.{ 0x5555555555555555, 0x0 }, U128.{ 0x1, 0x0 });
    check_u(U128.{ 0x5, 0x0 }, U128.{ 0x0, 0x1000000000 }, U128.{ 0x0, 0x0 }, U128.{ 0x5, 0x0 });
    check_u(U128.{ 0x0, 0x8000000000000000 }, U128.{ 0x0, 0x8000000000000000 }, U128.{ 0x1, 0x0 }, U128.{ 0x0, 0x0 });
    check_u(U128.{ 0xffffffffffffffff, 0xffffffffffffffff }, U128.{ 0xffffffffffffffff, 0xffffffffffffffff }, U128.{ 0x1, 0x0 }, U128.{ 0x0, 0x0 });
    check_u(U128.{ 0x46bec9b16e398115, 0x27e41b32 }, U128.{ 0x5aa54d38e5267eea, 0x5 }, U128.{ 0x773593e, 0x0 }, U128.{ 0x9c0a507c23a96a69, 0x4 });
    check_u(U128.{ 0x0, 0x0 }, U128.{ 0x9, 0x0 }, U128.{ 0x0, 0x0 }, U128.{ 0x0, 0x0 });
    check_u(U128.{ 0x5, 0x8000000000000000 }, U128.{ 0x0, 0x8000000000000000 }, U128.{ 0x1, 0x0 }, U128.{ 0x5, 0x0 });
    check_s(S128.{ 0x64, 0 }, S128.{ 0x7, 0 }, S128.{ 0xe, 0 }, S128.{ 0x2, 0 });
    check_s(S128.{ 0xffffffffffffff9c, -1 }, S128.{ 0x7, 0 }, S128.{ 0xfffffffffffffff2, -1 }, S128.{ 0xfffffffffffffffe, -1 });
    check_s(S128.{ 0x64, 0 }, S128.{ 0xfffffffffffffff9, -1 }, S128.{ 0xfffffffffffffff2, -1 }, S128.{ 0x2, 0 });
    check_s(S128.{ 0xffffffffffffff9c, -1 }, S128.{ 0xfffffffffffffff9, -1 }, S128.{ 0xe, 0 }, S128.{ 0xfffffffffffffffe, -1 });
    check_s(S128.{ 0x0, -9223372036854775808 }, S128.{ 0x2, 0 }, S128.{ 0x0, -4611686018427387904 }, S128.{ 0x0, 0 });
    check_s(S128.{ 0x0, -9223372036854775808 }, S128.{ 0xffffffffffffffff, -1 }, S128.{ 0x0, -9223372036854775808 }, S128.{ 0x0, 0 });
    check_s(S128.{ 0x0, -9223372036854775808 }, S128.{ 0xffffffffffffffff, 9223372036854775807 }, S128.{ 0xffffffffffffffff, -1 }, S128.{ 0xffffffffffffffff, -1 });
    check_s(S128.{ 0xffffffffffffffff, 9223372036854775807 }, S128.{ 0xffffffffffffffff, -1 }, S128.{ 0x1, -9223372036854775808 }, S128.{ 0x0, 0 });
    check_s(S128.{ 0xfffffffffffffff9, -1 }, S128.{ 0x0, 68719476736 }, S128.{ 0x0, 0 }, S128.{ 0xfffffffffffffff9, -1 });
    check_s(S128.{ 0x0, 68719476736 }, S128.{ 0xfffffffffffffffd, -1 }, S128.{ 0xaaaaaaaaaaaaaaab, -22906492246 }, S128.{ 0x1, 0 });
    check_s(S128.{ 0x0, -9223372036854775808 }, S128.{ 0x0, -9223372036854775808 }, S128.{ 0x1, 0 }, S128.{ 0x0, 0 });
    check_s(S128.{ 0x0, 0 }, S128.{ 0xfffffffffffffffb, -1 }, S128.{ 0x0, 0 }, S128.{ 0x0, 0 });
    print("ok\n");
}
