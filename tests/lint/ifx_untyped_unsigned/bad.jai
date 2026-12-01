#import "Basic";

take :: (x: u16) -> u16 {
    return x;
}

main :: () {
    c := true;
    a: u32 = ifx c 1 else 0;
    b: u8;
    b = ifx c 200 else 3;
    print("% % %\n", a, b, take(ifx c 7 else 8));
}
