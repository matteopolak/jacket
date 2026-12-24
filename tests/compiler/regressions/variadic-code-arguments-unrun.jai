// An argument of a `..Code` parameter is code: none of them runs unless the macro inserts it.
// Ours: how jaic passes code through variadic parameters.
#import "Basic";

calls := 0;

next :: () -> int {
    calls += 1;
    return calls;
}

values :: (args: ..Code) -> int #expand {
    return args.count;
}

baked :: ($args: ..Code) -> int #expand {
    return args.count;
}

last :: ($args: ..Code) -> int #expand {
    return #insert args[args.count - 1];
}

after_value :: (first: int, rest: ..Code) -> int #expand {
    return first * 10 + rest.count;
}

QUOTED :: Code.[#code next(), #code next()];

main :: () {
    assert(values() == 0);
    assert(values(next()) == 1);
    assert(values(next(), next(), next()) == 3);
    assert(values(args = next()) == 1);

    assert(baked() == 0);
    assert(baked(next()) == 1);
    assert(baked(next(), next(), next()) == 3);
    assert(baked(args = next()) == 1);
    assert(baked(..QUOTED) == 2);

    assert(after_value(4, next(), next()) == 42);
    assert(calls == 0, "% arguments ran", calls);

    // Inserting one runs that one.
    assert(last(next(), next(), next()) == 1);
    assert(calls == 1);
    print("ok\n");
}
