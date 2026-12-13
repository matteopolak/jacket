#import "Basic";

OFFSET :: 0;

main :: () {
    x := 7;
    data: [8] int;
    a := data[x - 7 + 0]; // lines up with neighbouring indices
    b := x + OFFSET; // a named constant may change
    c := 1.0 * cast(float) x;
    d := ((x >> 0) & 0xF) | ((x >> 4) & 0xF); // lines up with the other shifts

    total := 0;
    total += 1;
    total = total + 1;
    total *= 0;
    total |= ~0;
    total &= 0xF;
    ratio := 2.0;
    ratio += 0;
    ratio *= 1;
    values: [4] int;
    values[next(values.count)] += 0; // the index has an effect
    values[0] += 0 * x; // not a literal identity operand
    if x > 1 total += 0; // a bare body keeps its statement

    pointer := *total;
    pointer.* = pointer.* + next(0);

    print("% % % % % % %\n", a, b, c, d, total, ratio, values[0]);
}

next :: (n: int) -> int {
    return n;
}
