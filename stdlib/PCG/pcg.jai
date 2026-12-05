#import "Basic";

// The next 32 random bits, advancing the state. Any `u64` is a valid state, including 0.
//
// The sequence is fixed by the state, so a seed reproduces it on every platform.
//
// ```jai
// state: u64;
// random_seed(*state, 42);
// assert(state == 0x91778aed87ee5eb1); // seeding sets the state from the seed
// assert(random_get(*state) == 0x75830bbd);
// assert(random_get(*state) == 0x0e6dfdb2);
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/map_and_menu.jai:87]
random_get :: (state: *u64) -> u32 #no_aoc {
    old := state.*;

    state.* = old * 6364136223846793005 + 1442695040888963407;
    value := cast,trunc(u32) (((old >> 18) ^ old) >> 27);
    rotation := cast(u32) (old >> 59);

    return (value >> rotation) | (value << ((0 - rotation) & 31));
}

// A value in `[0, bound)` without modulo bias, drawn by rejecting the few low outputs that would make some results likelier. `bound` must not be 0 (an assert fails); with `bound` 1 the result is always 0.
//
// More than one draw may be consumed, so the state afterwards depends on the bound.
//
// ```jai
// state: u64;
// random_seed(*state, 9);
// counts: [6] int;
// for 1..6000 counts[random_get_within_bound(*state, 6)] += 1;
// for counts assert(it > 800 && it < 1200);
// ```
// Sources: [@dbechrd/jai-simpler, audio.jai:74]
random_get_within_bound :: (state: *u64, range: u32) -> u32 #no_aoc {
    assert(range != 0);
    threshold := (0 - range) % range;
    value := random_get(state);

    while value < threshold value = random_get(state);

    return value % range;
}

// The same as `random_get_within_bound`, kept as a second name for programs that call it.
random_get_within_bound2 :: (state: *u64, range: u32) -> u32 {
    return random_get_within_bound(state, range);
}

// Starts the generator from `new_seed`: the state becomes `seed * 6364136223846793005 + 1442695040888963407` (wrapping), so the first draw comes from that value. Equal seeds give equal sequences.
//
// Without a state it seeds the shared global. Writing a different `u64` straight into your own state is also valid; seeding only spreads small seeds over the 64 bits.
//
// ```jai
// a, b: u64;
// random_seed(*a, 1234);
// random_seed(*b, 1234);
// for 1..10 assert(random_get(*a) == random_get(*b));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:1175]
random_seed :: (state: *u64, new_seed: u32) #no_aoc {
    state.* = cast(u64) new_seed * 6364136223846793005 + 1442695040888963407;
}

// A `float` in `[0, 1)` made by dividing a 32-bit draw by `2^32`.
//
// A float has only 24 bits of precision, so a draw within 128 of the top would round up to `1.0`; those draws give the largest float below 1 instead, so `1` never occurs.
//
// ```jai
// state: u64;
// random_seed(*state, 3);
// for 1..1000 {
//     r := random_get_zero_to_one(*state);
//     assert(r >= 0 && r < 1);
// }
// ```
random_get_zero_to_one :: (state: *u64) -> float {
    // Draws within 128 of the top round up to exactly 1.0 in single precision; keep the result below 1.
    value := cast(float) random_get(state) / 4294967296;
    if value >= 1 return 0.99999994;

    return value;
}

// A `float` between `min` and `max`, interpolated from `random_get_zero_to_one`. The result is clamped into the range (so `max` itself can occur); equal bounds give that value.
//
// The bounds can be given in either order: with `min > max` the result lies between `max` and `min`.
//
// ```jai
// state: u64;
// random_seed(*state, 7);
// for 1..1000 {
//     v := random_get_within_range(*state, -1.0, 2.0);
//     assert(v >= -1 && v <= 2);
//     w := random_get_within_range(*state, 2.0, -1.0);
//     assert(w >= -1 && w <= 2);
// }
// assert(random_get_within_range(*state, 5.0, 5.0) == 5);
// ```
// Sources: [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:02:26], [@murky15/codebase, code/archive/bean_game/main.jai:1023], [@dbechrd/jai-simpler, audio.jai:60]
random_get_within_range :: (state: *u64, min: float, max: float) -> float {
    value := min + (max - min) * random_get_zero_to_one(state);

    // Rounding can land a hair outside the range; the bounds can be given in either order.
    low := ifx min <= max then min else max;
    high := ifx min <= max then max else min;

    if value < low return low;
    if value > high return high;

    return value;
}

// The next 32 random bits, advancing the state. Any `u64` is a valid state, including 0.
//
// The sequence is fixed by the state, so a seed reproduces it on every platform.
//
// ```jai
// state: u64;
// random_seed(*state, 42);
// assert(state == 0x91778aed87ee5eb1); // seeding sets the state from the seed
// assert(random_get(*state) == 0x75830bbd);
// assert(random_get(*state) == 0x0e6dfdb2);
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/map_and_menu.jai:87]
random_get :: inline () -> u32 {
    return random_get(*global_state);
}

// A value in `[0, bound)` without modulo bias, drawn by rejecting the few low outputs that would make some results likelier. `bound` must not be 0 (an assert fails); with `bound` 1 the result is always 0.
//
// More than one draw may be consumed, so the state afterwards depends on the bound.
//
// ```jai
// state: u64;
// random_seed(*state, 9);
// counts: [6] int;
// for 1..6000 counts[random_get_within_bound(*state, 6)] += 1;
// for counts assert(it > 800 && it < 1200);
// ```
// Sources: [@dbechrd/jai-simpler, audio.jai:74]
random_get_within_bound :: inline (bound: u32) -> u32 {
    return random_get_within_bound(*global_state, bound);
}

// Starts the generator from `new_seed`: the state becomes `seed * 6364136223846793005 + 1442695040888963407` (wrapping), so the first draw comes from that value. Equal seeds give equal sequences.
//
// Without a state it seeds the shared global. Writing a different `u64` straight into your own state is also valid; seeding only spreads small seeds over the 64 bits.
//
// ```jai
// a, b: u64;
// random_seed(*a, 1234);
// random_seed(*b, 1234);
// for 1..10 assert(random_get(*a) == random_get(*b));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:1175]
random_seed :: (new_seed: u32) {
    random_seed(*global_state, new_seed);
}

// A `float` in `[0, 1)` made by dividing a 32-bit draw by `2^32`.
//
// A float has only 24 bits of precision, so a draw within 128 of the top would round up to `1.0`; those draws give the largest float below 1 instead, so `1` never occurs.
//
// ```jai
// state: u64;
// random_seed(*state, 3);
// for 1..1000 {
//     r := random_get_zero_to_one(*state);
//     assert(r >= 0 && r < 1);
// }
// ```
random_get_zero_to_one :: () -> float {
    return random_get_zero_to_one(*global_state);
}

// A `float` between `min` and `max`, interpolated from `random_get_zero_to_one`. The result is clamped into the range (so `max` itself can occur); equal bounds give that value.
//
// The bounds can be given in either order: with `min > max` the result lies between `max` and `min`.
//
// ```jai
// state: u64;
// random_seed(*state, 7);
// for 1..1000 {
//     v := random_get_within_range(*state, -1.0, 2.0);
//     assert(v >= -1 && v <= 2);
//     w := random_get_within_range(*state, 2.0, -1.0);
//     assert(w >= -1 && w <= 2);
// }
// assert(random_get_within_range(*state, 5.0, 5.0) == 5);
// ```
// Sources: [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:02:26], [@murky15/codebase, code/archive/bean_game/main.jai:1023], [@dbechrd/jai-simpler, audio.jai:60]
random_get_within_range :: (min: float, max: float) -> float {
    return random_get_within_range(*global_state, min, max);
}

#scope_file

global_state: u64 = 1442695040888963407;
