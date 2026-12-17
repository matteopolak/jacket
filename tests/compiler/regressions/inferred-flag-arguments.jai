#import "Basic";

Flags :: enum_flags u32 {
    A;
    B;
    C;
}

pick :: (s: string, flags := Flags.A) -> u32 {
    return cast(u32) flags;
}

pick :: (n: int, reversed := false) -> u32 {
    return 99;
}

main :: () {
    assert(pick("x", .A | .C) == 5);
    assert(pick("x", (.A | .B | .C) & ~ .B) == 5);
    assert(pick(3) == 99);
    print("ok\n");
}
// Cites: [@jblow-stream-2022-03-13-ui-situation-uzs406dpshe, 2:53:48], [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:10:46], [@jblow-stream-2020-12-04-programming-oceananigans-8, 1:15:34]
