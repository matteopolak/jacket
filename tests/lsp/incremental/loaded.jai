// Ours: the file main.jai loads, for the incremental-equals-fresh checker.
area_of :: (body: Body) -> float {
    if body.shape == {
        case .CIRCLE; return 3.14 * cast(float) (body.size * body.size);
        case .SQUARE; return cast(float) (body.size * body.size);
        case; return cast(float) body.size;
    }
}

helper_sum :: (items: [] int) -> int {
    sum := 0;
    for items sum += it;
    return sum;
}

format_all :: (bodies: [] Body) -> [] string {
    out: [..] string;
    for bodies array_add(*out, describe(it));
    return out;
}
