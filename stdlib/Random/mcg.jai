#import "Basic";

// The generator's 128-bit state, as two halves. Seed it with `random_seed` before drawing: an all-zero state (a
// plain `state: Random_State;`) is a fixed point of the generator and only ever yields zero.
//
// Seeding keeps the low half odd, which is what gives the generator its full period; the draw itself needs no other setup.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 5);
// assert(random_get(*state) != 0);
// ```
// Sources: [@qiekn/ootss-cmd, src/game/time_stop.jai:10], [@notstrahinja/win9x-keygen, main.jai:4], [@jai-toolbox/random, module.jai:14]
Random_State :: struct {
    low: u64;
    high: u64;
}

// What `random_seed` accepts for a seed from the clock: any struct with a `u64` named `low` and an `s64` named `high`, such as an `Apollo_Time`.
// Sources: [@autols/hellclowng2mazesim, main.jai:17], [@shimusa/jai-tools, test_pathfinding.jai:67], [@lungsin/we-have-splitwise-at-home, splitbill.jai:318]
Some_Big_Time_Value :: struct {
    low: u64;
    high: s64;
}

// The next 64 random bits, advancing the state. Without a state it draws from `context.random_state`.
//
// All 64 bits are usable; take `% n` of the result for a small bound, remembering the slight bias that causes when `n` is not a power of two.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 42);
// first := random_get(*state);
//
// random_seed(*state, cast(u64) 42);
// assert(random_get(*state) == first); // same seed, same stream
// assert(random_get(*state) != first);
// ```
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:23:30], [@nulldonut/tm, modules/id/module.jai:64], [@arjenwitteveen/jai-midi, examples/output.jai:38]
random_get :: (state: *Random_State) -> u64 #no_aoc {
    high, low := multiply_64bits_with_overflow(state.low, 0x866458cd56f5e605);
    state.high = high + state.high * 0x866458cd56f5e605 + state.low * 0x0fc94e3bf4e9ab32;
    state.low = low;
    return state.high;
}

// Starts the generator from `new_seed`. A `u64` seed fully determines the stream, as does a `Random_State`, which is copied with its low half forced odd, or a time value (`low` and `high` are copied the same way).
//
// Without a state the context's generator is seeded. Seeding twice with equal values gives equal streams.
//
// ```jai
// a, b: Random_State;
// random_seed(*a, cast(u64) 7);
// random_seed(*b, cast(u64) 7);
// assert(random_get(*a) == random_get(*b));
//
// Time :: struct {
//     low: u64;
//     high: s64;
// }
// random_seed(*a, Time.{ 4, 9 });
// assert(a.low == 5 && a.high == 9);
// ```
// Sources: [@nulldonut/tm, modules/id/module.jai:58], [@notstrahinja/win9x-keygen, main.jai:62], [@jdiaz97/bombjai, src/core/main.jai:11]
random_seed :: inline (state: *Random_State, new_seed: u64) {
    state.* = .{ 1, new_seed };
}

// Starts the generator from `new_seed`. A `u64` seed fully determines the stream, as does a `Random_State`, which is copied with its low half forced odd, or a time value (`low` and `high` are copied the same way).
//
// Without a state the context's generator is seeded. Seeding twice with equal values gives equal streams.
//
// ```jai
// a, b: Random_State;
// random_seed(*a, cast(u64) 7);
// random_seed(*b, cast(u64) 7);
// assert(random_get(*a) == random_get(*b));
//
// Time :: struct {
//     low: u64;
//     high: s64;
// }
// random_seed(*a, Time.{ 4, 9 });
// assert(a.low == 5 && a.high == 9);
// ```
// Sources: [@nulldonut/tm, modules/id/module.jai:58], [@notstrahinja/win9x-keygen, main.jai:62], [@jdiaz97/bombjai, src/core/main.jai:11]
random_seed :: inline (state: *Random_State, new_seed: Random_State) {
    state.* = .{ new_seed.low | 1, new_seed.high };
}

// Starts the generator from `new_seed`. A `u64` seed fully determines the stream, as does a `Random_State`, which is copied with its low half forced odd, or a time value (`low` and `high` are copied the same way).
//
// Without a state the context's generator is seeded. Seeding twice with equal values gives equal streams.
//
// ```jai
// a, b: Random_State;
// random_seed(*a, cast(u64) 7);
// random_seed(*b, cast(u64) 7);
// assert(random_get(*a) == random_get(*b));
//
// Time :: struct {
//     low: u64;
//     high: s64;
// }
// random_seed(*a, Time.{ 4, 9 });
// assert(a.low == 5 && a.high == 9);
// ```
// Sources: [@nulldonut/tm, modules/id/module.jai:58], [@notstrahinja/win9x-keygen, main.jai:62], [@jdiaz97/bombjai, src/core/main.jai:11]
random_seed :: inline (state: *Random_State, time: $T/interface Some_Big_Time_Value) {
    state.* = .{ time.low | 1, cast(u64) time.high };
}

// The next 64 random bits, advancing the state. Without a state it draws from `context.random_state`.
//
// All 64 bits are usable; take `% n` of the result for a small bound, remembering the slight bias that causes when `n` is not a power of two.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 42);
// first := random_get(*state);
//
// random_seed(*state, cast(u64) 42);
// assert(random_get(*state) == first); // same seed, same stream
// assert(random_get(*state) != first);
// ```
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:23:30], [@nulldonut/tm, modules/id/module.jai:64], [@arjenwitteveen/jai-midi, examples/output.jai:38]
random_get :: inline () -> u64 {
    return random_get(*context.random_state);
}

// Starts the generator from `new_seed`. A `u64` seed fully determines the stream, as does a `Random_State`, which is copied with its low half forced odd, or a time value (`low` and `high` are copied the same way).
//
// Without a state the context's generator is seeded. Seeding twice with equal values gives equal streams.
//
// ```jai
// a, b: Random_State;
// random_seed(*a, cast(u64) 7);
// random_seed(*b, cast(u64) 7);
// assert(random_get(*a) == random_get(*b));
//
// Time :: struct {
//     low: u64;
//     high: s64;
// }
// random_seed(*a, Time.{ 4, 9 });
// assert(a.low == 5 && a.high == 9);
// ```
// Sources: [@nulldonut/tm, modules/id/module.jai:58], [@notstrahinja/win9x-keygen, main.jai:62], [@jdiaz97/bombjai, src/core/main.jai:11]
random_seed :: inline (new_seed: u64) {
    random_seed(*context.random_state, new_seed);
}

// Starts the generator from `new_seed`. A `u64` seed fully determines the stream, as does a `Random_State`, which is copied with its low half forced odd, or a time value (`low` and `high` are copied the same way).
//
// Without a state the context's generator is seeded. Seeding twice with equal values gives equal streams.
//
// ```jai
// a, b: Random_State;
// random_seed(*a, cast(u64) 7);
// random_seed(*b, cast(u64) 7);
// assert(random_get(*a) == random_get(*b));
//
// Time :: struct {
//     low: u64;
//     high: s64;
// }
// random_seed(*a, Time.{ 4, 9 });
// assert(a.low == 5 && a.high == 9);
// ```
// Sources: [@nulldonut/tm, modules/id/module.jai:58], [@notstrahinja/win9x-keygen, main.jai:62], [@jdiaz97/bombjai, src/core/main.jai:11]
random_seed :: inline (new_seed: Random_State) {
    random_seed(*context.random_state, new_seed);
}

// Starts the generator from `new_seed`. A `u64` seed fully determines the stream, as does a `Random_State`, which is copied with its low half forced odd, or a time value (`low` and `high` are copied the same way).
//
// Without a state the context's generator is seeded. Seeding twice with equal values gives equal streams.
//
// ```jai
// a, b: Random_State;
// random_seed(*a, cast(u64) 7);
// random_seed(*b, cast(u64) 7);
// assert(random_get(*a) == random_get(*b));
//
// Time :: struct {
//     low: u64;
//     high: s64;
// }
// random_seed(*a, Time.{ 4, 9 });
// assert(a.low == 5 && a.high == 9);
// ```
// Sources: [@nulldonut/tm, modules/id/module.jai:58], [@notstrahinja/win9x-keygen, main.jai:62], [@jdiaz97/bombjai, src/core/main.jai:11]
random_seed :: inline (time: $T/interface Some_Big_Time_Value) {
    random_seed(*context.random_state, time);
}

// A `float` in `[0, 1]`, both ends possible, from 24 random bits divided by `2^24 - 1`. The values are evenly spaced, 24 bits of resolution.
//
// Use `random_get_zero_to_one_open` when `1` must not occur, for example to index an array with `cast(int) (r * count)`.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 1);
// for 1..1000 {
//     r := random_get_zero_to_one(*state);
//     assert(r >= 0 && r <= 1);
// }
// ```
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:23:30], [@chowdhury-dsp/wdf_compiler, tests/rc_lowpass/rc_lowpass_test.jai:52], [@jdiaz97/bombjai, src/gameplay/bombs.jai:93]
random_get_zero_to_one :: inline (state: *Random_State) -> float {
    return cast(float) (random_get(state) & 0xffffff) / 16777215.0;
}

// A `float` in `[0, 1)`: 24 random bits divided by `2^24`, so `1` never occurs.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 1);
// for 1..1000 {
//     r := random_get_zero_to_one_open(*state);
//     assert(r >= 0 && r < 1);
//     assert(cast(int) (r * 10) < 10);
// }
// ```
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:23:30], [@creikey/fastcord, src/discord/analytics.jai:520], [@qiekn/jai-software-raytracer, src/camera.jai:118]
random_get_zero_to_one_open :: inline (state: *Random_State) -> float {
    return cast(float) (random_get(state) & 0xffffff) / 16777216.0;
}

// A `float64` in `[0, 1)` from all 64 random bits, rounding down to the largest value below 1 when the division would round up to 1. The values are not evenly spaced: the `float64` grid is finer near 0 than near 1, so prefer `random_get_zero_to_one_open_new` when an even grid matters.
// Sources: [@creikey/fastcord, src/tool_capture/driver.jai:48], [@lungsin/jai-cbrt, test.jai:88], [@carterhall/ender, main.jai:155]
random_get_zero_to_one_new :: (state: *Random_State) -> float64 #no_aoc {
    TWO_TO_THE_64TH :: 18446744073709551616.0;

    result := cast(float64) random_get(state) / TWO_TO_THE_64TH;
    if result == 1 return 0.9999999999999999;
    return result;
}

// A `float64` in `[0, 1)` built from 53 random bits, so every multiple of `2^-53` is equally likely. This is the form to prefer for double precision.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 3);
// for 1..1000 {
//     r := random_get_zero_to_one_open_new(*state);
//     assert(r >= 0 && r < 1);
// }
// ```
// Sources: [@qiekn/ootss-cmd, src/game/time_stop.jai:83]
random_get_zero_to_one_open_new :: (state: *Random_State) -> float64 {
    return cast(float64) (random_get(state) >> 11) / 9007199254740992.0;
}

// A `float` in `[0, 1]`, both ends possible, from 24 random bits divided by `2^24 - 1`. The values are evenly spaced, 24 bits of resolution.
//
// Use `random_get_zero_to_one_open` when `1` must not occur, for example to index an array with `cast(int) (r * count)`.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 1);
// for 1..1000 {
//     r := random_get_zero_to_one(*state);
//     assert(r >= 0 && r <= 1);
// }
// ```
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:23:30], [@chowdhury-dsp/wdf_compiler, tests/rc_lowpass/rc_lowpass_test.jai:52], [@jdiaz97/bombjai, src/gameplay/bombs.jai:93]
random_get_zero_to_one :: inline () -> float {
    return random_get_zero_to_one(*context.random_state);
}

// A `float` in `[0, 1)`: 24 random bits divided by `2^24`, so `1` never occurs.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 1);
// for 1..1000 {
//     r := random_get_zero_to_one_open(*state);
//     assert(r >= 0 && r < 1);
//     assert(cast(int) (r * 10) < 10);
// }
// ```
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:23:30], [@creikey/fastcord, src/discord/analytics.jai:520], [@qiekn/jai-software-raytracer, src/camera.jai:118]
random_get_zero_to_one_open :: inline () -> float {
    return random_get_zero_to_one_open(*context.random_state);
}

// A `float64` in `[0, 1)` from all 64 random bits, rounding down to the largest value below 1 when the division would round up to 1. The values are not evenly spaced: the `float64` grid is finer near 0 than near 1, so prefer `random_get_zero_to_one_open_new` when an even grid matters.
// Sources: [@creikey/fastcord, src/tool_capture/driver.jai:48], [@lungsin/jai-cbrt, test.jai:88], [@carterhall/ender, main.jai:155]
random_get_zero_to_one_new :: inline () -> float64 {
    return random_get_zero_to_one_new(*context.random_state);
}

// A `float64` in `[0, 1)` built from 53 random bits, so every multiple of `2^-53` is equally likely. This is the form to prefer for double precision.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 3);
// for 1..1000 {
//     r := random_get_zero_to_one_open_new(*state);
//     assert(r >= 0 && r < 1);
// }
// ```
// Sources: [@qiekn/ootss-cmd, src/game/time_stop.jai:83]
random_get_zero_to_one_open_new :: inline () -> float64 {
    return random_get_zero_to_one_open_new(*context.random_state);
}

// A float between `min` and `max`.
//
// - min: one end of the range. The ends may be given in either order.
// - max: the other end.

// A `float` between `min` and `max`, both ends possible, computed as `min + (max - min) * r` and clamped back into the range if rounding strays. Finite bounds too far apart for that difference are weighted as `min * (1 - r) + max * r`.
//
// The bounds can be given in either order: with `min > max` the result lies between `max` and `min`. Equal bounds give that value. The draw has 24 bits of resolution, so the result takes at most 2^24 distinct values across the range. An infinite bound gives an infinity or NaN.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 5);
// for 1..1000 {
//     v := random_get_within_range(*state, -2.0, 3.0);
//     assert(v >= -2 && v <= 3);
// }
// assert(random_get_within_range(*state, 4.0, 4.0) == 4);
// w := random_get_within_range(*state, 3.0, -2.0);
// assert(w >= -2 && w <= 3);
// ```
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:24:04], [@mimhufford/adventofcode, 2023/25.jai:51], [@notstrahinja/win9x-keygen, main.jai:7]
random_get_within_range :: inline (state: *Random_State, min: float, max: float) -> float {
    return Unit.between(min, max, random_get_zero_to_one(state));
}

// A `float` between `min` and `max`, both ends possible, computed as `min + (max - min) * r` and clamped back into the range if rounding strays. Finite bounds too far apart for that difference are weighted as `min * (1 - r) + max * r`.
//
// The bounds can be given in either order: with `min > max` the result lies between `max` and `min`. Equal bounds give that value. The draw has 24 bits of resolution, so the result takes at most 2^24 distinct values across the range. An infinite bound gives an infinity or NaN.
//
// ```jai
// state: Random_State;
// random_seed(*state, cast(u64) 5);
// for 1..1000 {
//     v := random_get_within_range(*state, -2.0, 3.0);
//     assert(v >= -2 && v <= 3);
// }
// assert(random_get_within_range(*state, 4.0, 4.0) == 4);
// w := random_get_within_range(*state, 3.0, -2.0);
// assert(w >= -2 && w <= 3);
// ```
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 1:24:04], [@mimhufford/adventofcode, 2023/25.jai:51], [@notstrahinja/win9x-keygen, main.jai:7]
random_get_within_range :: inline (min: float, max: float) -> float {
    return random_get_within_range(*context.random_state, min, max);
}

#scope_file

Unit :: #import "internal/numerics/unit-draw";

#add_context random_state: Random_State = .{ 1, 0 };
