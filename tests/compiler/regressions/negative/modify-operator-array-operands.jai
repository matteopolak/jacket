// The `#modify` of the only `operator +` turns two-element arrays down: the error for `x + y`
// carries its reason, as it does for struct operands.
operator + :: (a: [$N] $T, b: [N] T) -> [N] T #modify {
    return N == 3, "only three-element arrays add";
} {
    return a;
}

main :: () {
    x := float.[1, 2];
    y := float.[1, 2];
    z := x + y;
}
