// Ours: that jaic gives constants a type that holds them, in whatever order they are written.
#import "Basic";

one :: () -> u8 {
    return 1;
}

greatest :: (values: ..$T) -> int {
    best := 0;

    for values best = ifx cast(int) it > best then cast(int) it else best;

    return best;
}

BIG: s64 : 16777217;

main :: () {
    big: s64 = BIG;

    assert(BIG != 16777216.0 && big != 16777216.0);

    first := .[1, 300, #run one()];
    last := .[300, 1, #run one()];

    assert(first[1] == 300 && last[0] == 300);
    assert(greatest(1, 300, #run one()) == 300);
    print("ok\n");
}
