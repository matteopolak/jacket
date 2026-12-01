#import "Basic";

main :: () {
    c := true;
    a: u32 = ifx c cast(u32) 1 else 0;
    b: s64 = ifx c 1 else 0;
    d := ifx c 1 else 0;
    e: u32 = ifx c then a else 0;

    print("% % % %\n", a, b, d, e);
}
