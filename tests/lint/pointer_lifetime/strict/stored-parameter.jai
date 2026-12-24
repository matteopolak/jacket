// Ours: a by-value parameter's address outlives the call.
kept: *int;

keep :: (x: int) {
    kept = *x;
}

main :: () {
    keep(1);
}
