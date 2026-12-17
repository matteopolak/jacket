// An `operator +` on arrays with a `#modify` that takes three-element operands: those add
// through it. (negative/modify-operator-array-operands has the two-element case it rejects.)
#import "Basic";

operator + :: (a: [$N] $T, b: [N] T) -> [N] T #modify {
    return N == 3, "only three-element arrays add";
} {
    r: [N] T;
    for i: 0..N - 1 r[i] = a[i] + b[i];
    return r;
}

main :: () {
    a := float.[1, 2, 3];
    b := float.[10, 20, 30];
    c := a + b;

    assert(c[0] == 11 && c[1] == 22 && c[2] == 33);
    print("ok\n");
}
// Cites: [@judah-2024-04-22-jai-w-judah-003-modify, 0:09:57], [@jblow-2015-04-02-polymorphic-procedures-part-2, 0:30:53]
