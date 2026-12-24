// Ours: one element for a variadic once made the parameter a scalar in the body.
f :: (xs: ..int) -> int {
    return xs.count;
}

g :: #bake_arguments f(xs = 3);

main :: () {
    g();
}
