#import "Basic";
R :: #import "Random";

main :: () {
    high, low := multiply_64bits_with_overflow(0xffffffffffffffff, 0xffffffffffffffff);

    assert(high == 0xfffffffffffffffe && low == 1);
    state: R.Random_State;

    R.random_seed(*state, cast(u64) 0);
    assert(R.random_get(*state) == 0x0fc94e3bf4e9ab32);
    assert(state.low == 0x866458cd56f5e605);
    R.random_seed(*state, R.Random_State.{ 2, 5 });
    assert(state.low == 3 && state.high == 5);

    for 0..99 {
        value := R.random_get_zero_to_one_open(*state);
        assert(value >= 0 && value < 1);
        d := R.random_get_zero_to_one_open_new(*state);
        assert(d >= 0 && d < 1);
    }

    // The float helpers scale the low 24 bits of the next value.
    copy := state;
    raw := R.random_get(*copy);

    assert(R.random_get_zero_to_one(*state) == cast(float) (raw & 0xffffff) / 16777215.0);
    copy = state;
    raw = R.random_get(*copy);
    assert(R.random_get_zero_to_one_open(*state) == cast(float) (raw & 0xffffff) / 16777216.0);

    // Reversed bounds give a value between them.
    reversed := R.random_get_within_range(*state, 3, -3);

    assert(reversed >= -3 && reversed <= 3);

    print("ok\n");
}

// Cites: [@arjenwitteveen/jai-midi, examples/output.jai:38], [@jai-toolbox/random, module.jai:14]
//= stdout
//| ok
