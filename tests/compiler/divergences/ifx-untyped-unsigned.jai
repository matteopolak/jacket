// `ifx` of two number literals takes the target's type when both fit, as a lone literal does (`a:
// u32 = 1;`).

#import "Basic";

take :: (x: u16) -> u16 {
    return x;
}

main :: () {
    c := true;
    a: u32 = ifx c 1 else 0; // 1 and 0 both fit u32
    b: u8;
    b = ifx c 200 else 3; // 200 and 3 both fit u8
    print("% % %\n", a, b, take(ifx c 7 else 8));
    assert(a == 1 && b == 200 && take(ifx c 7 else 8) == 7);
    print("ok\n");
}
