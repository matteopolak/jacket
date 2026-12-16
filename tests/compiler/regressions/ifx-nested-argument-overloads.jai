// An `ifx` argument whose branches are `ifx` themselves picks the overload they fit, as one
// whose branches are plain values does.
#import "Basic";

Box :: struct {
    n: s64;
}

take :: (box: Box) -> s64 {
    return 1;
}

take :: (number: s64) -> s64 {
    return 2;
}

main :: () {
    value: s64 = 3;
    other: s64 = 4;
    yes := value > 1;

    assert(take(ifx yes then (ifx yes then value else other) else (ifx yes then other else value)) == 2);
    assert(take(ifx yes then (ifx yes then Box.{ 1 } else Box.{ 2 }) else (ifx yes then Box.{ 3 } else Box.{ 4 })) == 1);
}
