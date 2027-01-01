#import "Basic";

main :: () {
    x := 7;
    a := x;
    b := x;
    c := x;
    d := x * 2;
    e := (x + x) * 3;

    total := 0;

    if x > 1 {
    } // only the statement goes

    // A `case` and an `#if` branch hold statement lists, as a block does.
    if x == {
        case 7;
    }

    #if OS != .NONE {
    }

    values: [4] int;

    print("% % % % % % %\n", a, b, c, d, e, total, values[0]);
}
