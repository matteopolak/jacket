// A polymorphic struct parameter's type may be a type parameter declared after it: `$N: I` takes the
// type `I` that `$I: Type = u32` gives, or the one the caller passes.
#import "Basic";

Fixed :: struct($T: Type, $N: I, $I: Type = u32) {
    data: [N] T;
    count: u32;
}

index_type :: (f: Fixed) -> Type {
    return f.I;
}

main :: () {
    a: Fixed(int, 4);

    assert(a.data.count == 4);
    assert(type_of(a.N) == u32);
    assert(a.I == u32);

    b: Fixed(float, 3, u8);

    assert(b.data.count == 3);
    assert(type_of(b.N) == u8);
    assert(b.I == u8);

    c: Fixed(int, 2, I = s16);

    assert(type_of(c.N) == s16);
    assert(index_type(a) == u32);
    print("ok\n");
}
