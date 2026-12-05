// A signed 128-bit integer as two 64-bit halves. There is no arithmetic operator on it; `Apollo_Time` is the main user.
// Sources: [@notstrahinja/win9x-keygen, main.jai:62], [@fda0/mati-engine, mati.jai:482], [@ivo-balbaert/the_way_to_jai, examples/50/50.1_guessing_game_linux.jai:76]
S128 :: struct {
    low: u64;
    high: s64;
}

// An unsigned 128-bit integer as two 64-bit halves.
// Sources: [@dro5ssin/jai-chd, chd.jai:57], [@bhattaraiashish/pixl, modules/Raddbg/example.jai:63], [@dirthutgames/emberborn-voxel, modules/raddbg_markup/example.jai:63]
U128 :: struct {
    low: u64;
    high: u64;
}

// What a failed [U128] operation returns: every bit set.
U128_ERROR :: U128.{ 0xffffffffffffffff, 0xffffffffffffffff };
// What a failed [S128] operation returns, such as a division by zero: every bit set, which is -1.
// Sources: [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 1:49:05]
S128_ERROR :: S128.{ 0xffffffffffffffff, -1 };

// Returns whether `a` and `b` are the same 128-bit value.
// Sources: [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:04:23], [@ahmedqarmout2/raylib-jai, examples/shaders/shaders_hot_reloading.jai:64], [@judah-caruso/jai-hot-reload, source/host.jai:59]
operator == :: inline (a: S128, b: S128) -> bool {
    return a.low == b.low && a.high == b.high;
}

// Returns whether `a` is zero.
operator ! :: inline (a: S128) -> bool {
    return a.low == 0 && a.high == 0;
}

// Returns whether `a` is less than `b`, comparing as signed values.
// Sources: [@dsvdiniz/habit-tracker, habit-tracker.jai:223]
operator < :: (a: S128, b: S128) -> bool {
    if a.high != b.high return a.high < b.high;
    return a.low < b.low;
}

// Returns whether `a` is less than or equal to `b`, comparing as signed values.
operator <= :: (a: S128, b: S128) -> bool {
    if a.high != b.high return a.high < b.high;
    return a.low <= b.low;
}

// Returns whether `a` is greater than `b`, comparing as signed values.
// Sources: [@max3a3/sdl3_jacket_jai, src/engine/asset_baker.jai:22], [@qiekn/enigmash, src/game/session.jai:292], [@dsvdiniz/habit-tracker, habit-tracker.jai:215]
operator > :: (a: S128, b: S128) -> bool {
    if a.high != b.high return a.high > b.high;
    return a.low > b.low;
}

// Returns whether `a` is greater than or equal to `b`, comparing as signed values.
// Sources: [@clorl/chai-8, main.jai:69]
operator >= :: (a: S128, b: S128) -> bool {
    if a.high != b.high return a.high > b.high;
    return a.low >= b.low;
}

// Adds `a` and `b`. The sum wraps around on overflow.
// Sources: [@mimhufford/adventofcode, 2015/2015.jai:11], [@rluba/jai-postgres, module.jai:406], [@arjenwitteveen/jai-midi, platforms/linux.jai:400]
operator + :: (a: S128, b: S128) -> S128 #no_aoc {
    low := a.low + b.low;
    carry: s64 = ifx low < a.low then 1 else 0;
    return .{ low, a.high + b.high + carry };
}

// Subtracts `b` from `a`. The difference wraps around on overflow.
// Sources: [@mimhufford/adventofcode, 2015/2015.jai:10], [@konnortimmons1297/code_searcher, code_search.jai:820], [@qiekn/enigmash, src/main.jai:35]
operator - :: (a: S128, b: S128) -> S128 #no_aoc {
    borrow: s64 = ifx a.low < b.low then 1 else 0;
    return .{ a.low - b.low, a.high - b.high - borrow };
}

// Subtracts `b` from `a`. The difference wraps around on underflow.
// Sources: [@mimhufford/adventofcode, 2015/2015.jai:10], [@konnortimmons1297/code_searcher, code_search.jai:820], [@qiekn/enigmash, src/main.jai:35]
operator - :: (a: U128, b: U128) -> U128 #no_aoc {
    borrow: u64 = ifx a.low < b.low then cast(u64) 1 else 0;
    return .{ a.low - b.low, a.high - b.high - borrow };
}

// Multiplies two 64-bit numbers without losing the top half: the 128-bit product comes back as `high` and `low`.
//
// ```jai
// high, low := multiply_64bits_with_overflow(0xffffffffffffffff, 2);
// assert(high == 1 && low == 0xfffffffffffffffe);
// ```
// Sources: [@wz-wahffle/n64, src/cpu-instrs.jai:147], [@lunatoid/rematch, modules/Rematch/match.jai:856], [@daseinphaos/rematch, modules/Rematch/match.jai:915]
multiply_64bits_with_overflow :: (a: u64, b: u64) -> (high: u64, low: u64) #no_aoc {
    a0 := a & 0xffffffff;
    a1 := a >> 32;
    b0 := b & 0xffffffff;
    b1 := b >> 32;
    w0 := a0 * b0;
    t := a1 * b0 + (w0 >> 32);
    w1 := (t & 0xffffffff) + a0 * b1;

    return a1 * b1 + (t >> 32) + (w1 >> 32), (w1 << 32) | (w0 & 0xffffffff);
}

// Widens an unsigned integer (`u8` to `u64`) to a `U128`.
//
// ```jai
// x := to_u128(cast(u64) 7);
// assert(x.low == 7 && x.high == 0);
// ```
// Sources: [@gmoshkin/dotfiles, jai/pageview.jai:8950]
to_u128 :: (a: $T) -> U128 #modify {
    return T == u8 || T == u16 || T == u32 || T == u64, "to_u128 requires a built-in unsigned integer type";
} {
    return .{ cast(u64) a, 0 };
}

// Widens any integer to an `S128`, with sign extension.
//
// ```jai
// x := to_s128(-1);
// assert(x.high == -1);
// ```
// Sources: [@bhattaraiashish/pixl, modules/Raddbg/example.jai:67], [@dirthutgames/emberborn-voxel, modules/raddbg_markup/example.jai:67], [@charlesastaylor/jai-raddebugger, example.jai:67]
to_s128 :: (a: $T) -> S128 #modify {
    return (cast(*Type_Info) T).type == .INTEGER, "to_s128 requires a reflected integer type";
} {
    return .{ cast,no_check(u64) a, (cast,no_check(s64) a) >> 63 };
}

// Shifts the bits of `a` right by `x`, filling with zeros rather than the sign bit. A shift of 128
// or more gives zero.
//
// ```jai
// minus_one := S128.{ 0xffffffffffffffff, -1 };
// shifted := logical_shift_right(minus_one, 64);
// assert(shifted.low == 0xffffffffffffffff && shifted.high == 0);
// ```
logical_shift_right :: (a: S128, $$x: u8) -> S128 {
    if x == 0 return a;
    if x >= 128 return .{};

    high := cast,no_check(u64) a.high;
    if x >= 64 return .{ high >> (x - 64), 0 };

    return .{ (a.low >> x) | (high << (64 - x)), cast(s64) (high >> x) };
}

// Divides `u` by `v`. The third result is `true` when `v` is zero, and the others are then `U128_ERROR`.
//
// ```jai
// q, r, error := unsigned_divide_with_remainder(to_u128(cast(u64) 100), to_u128(cast(u64) 7));
// assert(!error && q.low == 14 && r.low == 2);
// ```
unsigned_divide_with_remainder :: (u: U128, v: U128) -> quotient: U128, remainder: U128, overflow_or_divide_by_zero: bool #no_aoc {
    if v.low == 0 && v.high == 0 return U128_ERROR, U128_ERROR, true;

    q: U128;
    r: U128;
    bit: s64 = 127;

    while bit >= 0 {
        carry := r.high >> 63;

        r.high = (r.high << 1) | (r.low >> 63);
        r.low <<= 1;
        if bit >= 64 r.low |= (u.high >> (bit - 64)) & 1;
        else r.low |= (u.low >> bit) & 1;

        if carry != 0 || r.high > v.high || (r.high == v.high && r.low >= v.low) {
            borrow: u64;
            if r.low < v.low borrow = 1;

            r.low -= v.low;
            r.high -= v.high + borrow;
            if bit >= 64 q.high |= (cast(u64) 1) << (bit - 64);
            else q.low |= (cast(u64) 1) << bit;
        }

        bit -= 1;
    }

    return q, r, false;
}

// Like `unsigned_divide_with_remainder`, for `S128`. The quotient rounds toward zero.
// Sources: [@dlandahl/theos-2, kernel/time.jai:933]
signed_divide_with_remainder :: inline (dividend: S128, divisor: S128) -> quotient: S128, remainder: S128, overflow_or_divide_by_zero: bool #no_aoc {
    if dividend.low == 0 && dividend.high == -9223372036854775808 && divisor.low == 0xffffffffffffffff && divisor.high == -1 return S128_ERROR, S128_ERROR, true;

    a := U128.{ dividend.low, cast,no_check(u64) dividend.high };
    b := U128.{ divisor.low, cast,no_check(u64) divisor.high };

    if dividend.high < 0 a = negate_wide(a);
    if divisor.high < 0 b = negate_wide(b);

    q, r, error := unsigned_divide_with_remainder(a, b);
    if error return S128_ERROR, S128_ERROR, true;
    if (dividend.high < 0) != (divisor.high < 0) q = negate_wide(q);
    if dividend.high < 0 r = negate_wide(r);

    return S128.{ q.low, cast,no_check(s64) q.high }, S128.{ r.low, cast,no_check(s64) r.high }, false;
}

#if CPU == .X64 {
    // Checks 128-bit unsigned division against known cases and, with `random_iterations`, against
    // random ones from `random_get`. A wrong result fails an assert. X64 only.
    test_unsigned_division :: (random_iterations := 0, random_get: () -> u64 = null) {
        exercise_unsigned_division(0, 0, 1);
        exercise_unsigned_division(0xffffffffffffffff, 0, 1);
        exercise_unsigned_division(0, 1, 3);
        exercise_unsigned_division(0xffffffffffffffff, 1, 2);
        exercise_unsigned_division(0xffffffffffffffff, 0xfffffffffffffffe, 0xffffffffffffffff);

        if random_iterations > 0 assert(random_get != null);

        iteration: int;
        while iteration < random_iterations {
            divisor := random_get();

            assert(divisor != 0);
            high := random_get() % divisor;
            low := random_get();

            exercise_unsigned_division(low, high, divisor);
            iteration += 1;
        }
    }
}

#scope_file
exercise_unsigned_division :: (low: u64, high: u64, divisor: u64) #no_aoc {
    quotient, remainder, error := unsigned_divide_with_remainder(.{ low, high }, .{ divisor, 0 });

    print("%:% / % = % remainder %\n", high, low, divisor, quotient.low, remainder.low);
    assert(!error && quotient.high == 0 && remainder.high == 0 && remainder.low < divisor);
    product_high, product_low := multiply_64bits_with_overflow(quotient.low, divisor);
    reconstructed_low := product_low + remainder.low;
    carry: u64;

    if reconstructed_low < product_low carry = 1;

    assert(reconstructed_low == low && product_high + carry == high);
}

negate_wide :: (v: U128) -> U128 #no_aoc {
    low := 0 - v.low;
    high := ~v.high;
    if low == 0 high += 1;
    return .{ low, high };
}
