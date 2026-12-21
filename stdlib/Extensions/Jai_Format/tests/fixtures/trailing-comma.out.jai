// A comma after the last item lays the list out one item per line.
add :: (
    a: int,
    b: int,
) -> (
    int,
    int,
) {
    return a, b;
}

wide :: (
    first_argument: int,
    second_argument: int,
    third_argument: int,
) -> int {
    return 0;
}

main :: () {
    f(
        1,
        2,
        3,
    );
    f(
        1,
    );
    f(
        a = 1,
        b = 2,
    );
    #run g(
        1,
        2,
    );

    point := Point.{
        x = 1,
        y = 2,
    };
    point = Point.{
        x = 1,
        y = 2,
    };
    pair := Pair.{
        1, 2,
    };
    pair = {
        1, 2,
    };

    list := int.[
        1, 2, 3,
    ];
    list = int.[
        1,
        2,
        3,
    ];
    grid := float.[
        1, 0, 0,
        0, 1, 0,
        0, 0, 1,
    ];
    words := string.[
        "a", "b", "c",
        "d",
    ];
    empty := int.[];
}
