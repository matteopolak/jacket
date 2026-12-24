// A space after the comma of a cast's flags does not change what the cast is.
main :: () {
    a := cast, no_check(u64) (1 << sq);
    b := cast, trunc, no_check(u8) (v >> 8);
    c :: cast, no_check(HRESULT) -2147467260;
    d := cast,no_check(T) - 1;
    e := cast(u8) (x & 1);
    f := cast(T) - 1;
    g := cast,no_check(float).5;
    h := cast, trunc, no_check (float).25;
    i >>=, logical 1;
    j := k >>, logical -1;
    n := k <<, small 2;
    k >>=, small 2;
    l := S.{ x, cast,
no_check(s64) y };
    m := f(a, xx,
force b);
}
