// Deep_Copy copies what a struct points to, so the copy's array has its own elements.

#import "Basic";
#import "Deep_Copy";

S :: struct {
    a: [] u32;
}

main :: () {
    src: [3] u32 = .[1, 2, 3];
    s: S;
    s.a = src;
    c := Deep_Copy(*s, .{}); // copies s and the array s.a points at
    c.a[0] = 99; // writing the copy leaves the source alone
    print("copy count = % (want 3)\n", c.a.count);
    print("src data = %, copy data = % (want different)\n", s.a.data, c.a.data);
    print("src[0] = % (want 1)\n", src[0]);
    assert(c.a.count == 3);
    assert(c.a.data != s.a.data);
    assert(src[0] == 1);
    print("ok\n");
}
