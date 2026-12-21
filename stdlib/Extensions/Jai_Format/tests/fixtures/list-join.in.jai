// Without a comma after the last item, a list written over several lines is joined.
main :: () {
    f(1, 2,
      3);
    f(
        1,
        2
    );
    f(a,
      b,
      c);
    callback(first,
        second, third,
        fourth);
    point := Point.{ x = 1,
                     y = 2 };
    list := int.[
        1, 2, 3,
        4, 5, 6
    ];
    pair := Pair.{
        1,
        2
    };
    pair = {
        1,
        2
    };
    single(
        one
    );
    if call(a,
            b) && other(c,
                        d) {
        use(a);
    }
    use(some_function(first_argument, second_argument, third_argument, fourth_argument), also_another_argument, last);
}

join_params :: (a: int,
                b: int) -> (int,
                            int) {
    return a, b;
}
