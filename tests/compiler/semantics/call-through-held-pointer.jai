// Ours: calls through function pointers that sit in registers, with as many integer arguments as a
// target passes in registers and more, and a result that comes back through memory or in
// pieces: after the call, the registers its operands used are free again.
#import "Basic";

One :: struct {
    value: s32;
}

Two :: struct {
    a: s64;
    b: s64;
}

Small :: #type (a: s32, b: s32, c: s32, d: s32, e: s32, f: s32, g: s32) -> One #c_call;
Pair :: #type (a: s64, b: s64, c: s64, d: s64, e: s64, f: s64, g: s64, h: s64, i: s64) -> Two #c_call;

small :: (a: s32, b: s32, c: s32, d: s32, e: s32, f: s32, g: s32) -> One #c_call {
    return .{ a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7 };
}

pair :: (a: s64, b: s64, c: s64, d: s64, e: s64, f: s64, g: s64, h: s64, i: s64) -> Two #c_call {
    return .{ a + b + c + d, e + f + g + h + i };
}

checked :: (procs: *Small, n: s32) -> s32 {
    proc := procs.*;
    k := n + 1;
    if proc == null return k;
    return proc(k, 2, 3, 4, 5, 6, 7).value;
}

chained :: (procs: *Small) -> s32 {
    first := procs.*;
    second := (procs + 1).*;
    x := first(1, 2, 3, 4, 5, 6, 7);
    y := second(x.value, 2, 3, 4, 5, 6, 7);
    z := first(y.value, 2, 3, 4, 5, 6, 7);

    return z.value;
}

wide :: (procs: *Pair, n: s64) -> s64 {
    proc := procs.*;
    if proc == null return n;

    x := proc(n, 2, 3, 4, 5, 6, 7, 8, 9);
    y := proc(x.a, x.b, 3, 4, 5, 6, 7, 8, 9);

    return y.a * 1000 + y.b;
}

main :: () {
    smalls: [2] Small;
    smalls[0] = small;
    smalls[1] = small;
    pairs: [1] Pair;
    pairs[0] = pair;
    print("% % %\n", checked(smalls.data, 1), chained(smalls.data), wide(pairs.data, 1));
}
