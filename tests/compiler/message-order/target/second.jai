Other :: struct {
    weight: float;
}

weigh :: (other: Other) -> float {
    return other.weight;
}

main :: () {
    weigh(.{ 2 });
}
