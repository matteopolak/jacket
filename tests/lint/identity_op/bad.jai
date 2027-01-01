#import "Basic";

main :: () {
    x := 7;
    a := x + 0;
    b := 1 * x;
    c := x - 0;
    d := (x | 0) * 2;
    e := (x + x + 0) * 3;

    total := 0;
    total = total + 0;
    total = total * 1;
    total = total - 0;
    total = total / 1;
    total = total | 0;
    total = total << 0;
    total = 0 + total;
    total += 0;
    total -= 0;
    total *= 1;
    total /= 1;
    total |= 0;
    total ^= 0;
    total <<= 0;
    total >>= 0;
    total &= ~0;
    total = total & ~0;

    if x > 1 {
        total += 0;
    } // only the statement goes

    // A `case` and an `#if` branch hold statement lists, as a block does.
    if x == {
        case 7;
            total += 0;
    }

    #if OS != .NONE {
        total *= 1;
    }

    values: [4] int;
    values[x] += 0;
    values[x] = values[x] * 1;

    print("% % % % % % %\n", a, b, c, d, e, total, values[0]);
}
