// Range bounds can be given in either order and the result stays inside the range.
#import "Basic";
R :: #import "Random";

main :: () {
    state: R.Random_State;

    R.random_seed(*state, cast(u64) 5);

    varied := false;
    first := R.random_get_within_range(*state, 10, 2);

    for 0..9999 {
        value := R.random_get_within_range(*state, 10, 2);

        assert(value >= 2 && value <= 10);
        if value != first varied = true;

        value = R.random_get_within_range(*state, 2, 10);
        assert(value >= 2 && value <= 10);
    }

    assert(varied);
    assert(R.random_get_within_range(*state, 4, 4) == 4);

    // The distance between these bounds is larger than any `float`.
    below, above: int;

    for 0..99 {
        value := R.random_get_within_range(*state, -3.0e38, 3.0e38);
        assert(value >= -3.0e38 && value <= 3.0e38);
        if value < -1.0e38 below += 1;
        if value > 1.0e38 above += 1;
    }

    assert(below > 0 && above > 0, "% below, % above", below, above);
    print("ok\n");
}

// Cites: [@mimhufford/adventofcode, 2023/25.jai:51], [@jai-toolbox/random, module.jai:14]
//= stdout
//| ok
