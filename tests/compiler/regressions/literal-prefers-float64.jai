// Between float32 and float64 overloads an untyped literal, float or integer, picks float64; a
// typed argument still decides when it is the other operand.
// rules: num.4
#import "Basic";

lg :: (x: float64) -> float64 {
    return 64;
}

lg :: (x: float32) -> float32 {
    return 32;
}

pick :: (x: s32) -> int {
    return 1;
}

pick :: (x: float64) -> int {
    return 2;
}

mix :: (a: float32, b: float32) -> float32 {
    return 32;
}

mix :: (a: float64, b: float64) -> float64 {
    return 64;
}

main :: () {
    a := lg(2);
    b := lg(2.5);
    f: float32 = 1;
    c := mix(f, 2.5);
    d := mix(1.5, 2.5);

    if type_of(a) != float64 || type_of(b) != float64 exit(1);
    if pick(3) != 1 exit(2);
    if type_of(c) != float32 || type_of(d) != float64 exit(3);

    print("ok\n");
}
