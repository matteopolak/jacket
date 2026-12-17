// `*T.{..}` takes the address of a literal that is built anew each time it is evaluated, so a
// write through the pointer never shows up in a later evaluation.
// Cites: [@hywlzx/breakout-jai, game.jai:43], [@hywlzx/breakout-jai, game.jai:79]
#import "Basic";

Counter :: struct {
    n: int;
}

bump :: () -> int {
    c := *Counter.{ 0 };
    c.n += 1;
    return c.n;
}

bump_parenthesized :: () -> int {
    c := *(Counter.{ 10 });
    c.n += 1;
    return c.n;
}

main :: () {
    for 1..3 {
        if bump() != 1 exit(1);
        if bump_parenthesized() != 11 exit(2);
    }

    for 1..3 {
        p := *Counter.{ 7 };
        if p.n != 7 exit(3);
        p.n = 99;
    }

    first := *Counter.{ 1 };
    second := *Counter.{ 1 };

    if first == second exit(4);
    if first.n + second.n != 2 exit(5);

    print("ok\n");
}
