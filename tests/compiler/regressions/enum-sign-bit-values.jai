// A member of a signed `enum_flags` that takes the sign bit has the same value as a constant as in
// a variable: the number its type holds.
// Ours: a constant expression has the value it has at run time.
E :: enum_flags s8 {
    A :: 64;
    B;
}

W :: enum_flags s16 {
    A :: 0x4000;
    B;
}

F :: enum s8 {
    HIGH :: 0x80;
    NEXT;
}

main :: () {
    e := E.B;
    w := W.B;
    f := F.HIGH;

    assert(cast(int) E.B == -128 && cast(int) e == -128);
    assert(cast(int) W.B == -32768 && cast(int) w == -32768);
    assert(cast(int) F.HIGH == -128 && cast(int) f == -128);
    assert(cast(int) F.NEXT == -127);
    assert((E.B > E.A) == (e > E.A));
    assert((E.B | E.A) == (e | E.A));
    assert(tprint("%", E.B) == "B" && tprint("%", e) == "B");
}

#import "Basic";
