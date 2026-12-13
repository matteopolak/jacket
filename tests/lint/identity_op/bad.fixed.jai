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

    values: [4] int;

    print("% % % % % % %\n", a, b, c, d, e, total, values[0]);
}
