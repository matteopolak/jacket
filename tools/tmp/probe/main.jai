#import "Basic";

Colour :: enum u8 {
    RED;
    GREEN;
    BLUE;
}

Shape :: struct {
    name: string;
    size: int;
    colour: Colour;
    scale: float;
}

origin := 7;

inner :: (s: *Shape, n: int, f: float) -> int {
    sum := s.size + n;
    ratio: float64 = 0.5;
    return sum + cast(int) (ratio + f);
}

total :: (s: Shape, n: int) -> int {
    copy := s;
    r := inner(*copy, n, 1.5);
    return r + 1;
}

main :: () {
    numbers: [..] int;

    array_add(*numbers, 4);
    array_add(*numbers, 5);
    fixed: [3] int = .[1, 2, 3];
    shape := Shape.{ "box", 3, .GREEN, 2.5 };

    for i: 0..2 {
        result := total(shape, i);
        print("total %\n", result);
    }

    print("% %\n", fixed, origin);
}
