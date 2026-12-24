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

// What a failed [S128] operation returns, such as a division by zero: every bit set, which is -1.
// Sources: [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature, 1:49:05]
S128_ERROR :: S128.{ 0xffffffffffffffff, -1 };

// Returns whether `a` and `b` are the same 128-bit value.
// Sources: [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:04:23], [@ahmedqarmout2/raylib-jai, examples/shaders/shaders_hot_reloading.jai:64], [@judah-caruso/jai-hot-reload, source/host.jai:59]
operator == :: inline (a: S128, b: S128) -> bool {
    return a.low == b.low && a.high == b.high;
}

// Returns whether `a` is zero, as `if !t` asks of an `Apollo_Time` that was never set.
// Sources: [@fda0/treasure, src/baker/baker_main.jai:251]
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
// Sources: [@creikey/fastcord, build.jai:823]
operator <= :: (a: S128, b: S128) -> bool {
    if a.high != b.high return a.high < b.high;
    return a.low <= b.low;
}

// Returns whether `a` is greater than `b`, comparing as signed values.
// Sources: [@qiekn/enigmash, src/game/session.jai:292], [@dsvdiniz/habit-tracker, habit-tracker.jai:215], [@lunatoid/rematch, modules/Rematch/match.jai:569]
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

// Adds `a` and `b`. The sum wraps around on overflow.
//
// ```jai
// assert(U128.{ 0xffffffffffffffff, 0 } + U128.{ 1, 0 } == U128.{ 0, 1 });
// ```
// Sources: [@mimhufford/adventofcode, 2015/2015.jai:11], [@rluba/jai-postgres, module.jai:406], [@arjenwitteveen/jai-midi, platforms/linux.jai:400]
operator + :: (a: U128, b: U128) -> U128 #no_aoc {
    low := a.low + b.low;
    carry: u64 = ifx low < a.low then cast(u64) 1 else 0;
    return .{ low, a.high + b.high + carry };
}

// Subtracts `b` from `a`. The difference wraps around on underflow.
// Sources: [@mimhufford/adventofcode, 2015/2015.jai:10], [@konnortimmons1297/code_searcher, code_search.jai:820], [@qiekn/enigmash, src/main.jai:35]
operator - :: (a: U128, b: U128) -> U128 #no_aoc {
    borrow: u64 = ifx a.low < b.low then cast(u64) 1 else 0;
    return .{ a.low - b.low, a.high - b.high - borrow };
}

// Returns whether `a` and `b` are the same 128-bit value.
// Sources: [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:04:23], [@ahmedqarmout2/raylib-jai, examples/shaders/shaders_hot_reloading.jai:64], [@judah-caruso/jai-hot-reload, source/host.jai:59]
operator == :: inline (a: U128, b: U128) -> bool {
    return a.low == b.low && a.high == b.high;
}

// Returns whether `a` is less than `b`.
// Sources: [@dsvdiniz/habit-tracker, habit-tracker.jai:223]
operator < :: (a: U128, b: U128) -> bool {
    if a.high != b.high return a.high < b.high;
    return a.low < b.low;
}

// Returns whether `a` is less than or equal to `b`.
// Sources: [@creikey/fastcord, build.jai:823]
operator <= :: (a: U128, b: U128) -> bool {
    if a.high != b.high return a.high < b.high;
    return a.low <= b.low;
}

// Returns whether `a` is greater than `b`.
// Sources: [@qiekn/enigmash, src/game/session.jai:292], [@dsvdiniz/habit-tracker, habit-tracker.jai:215], [@lunatoid/rematch, modules/Rematch/match.jai:569]
operator > :: (a: U128, b: U128) -> bool {
    if a.high != b.high return a.high > b.high;
    return a.low > b.low;
}

// Returns whether `a` is greater than or equal to `b`.
// Sources: [@clorl/chai-8, main.jai:69]
operator >= :: (a: U128, b: U128) -> bool {
    if a.high != b.high return a.high > b.high;
    return a.low >= b.low;
}

// Multiplies `a` by `b`. The product wraps around on overflow.
//
// ```jai
// assert(U128.{ 6, 0 } * U128.{ 7, 0 } == U128.{ 42, 0 });
// ```
// Sources: [@mimhufford/adventofcode, 2019/22.jai:35], [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:1340]
operator * :: (a: U128, b: U128) -> U128 #no_aoc {
    high, low := multiply_64bits_with_overflow(a.low, b.low);

    return .{ low, high + a.high * b.low + a.low * b.high };
}

// Shifts `a` left by `count` bits. A count outside 0 to 127 stops the program.
//
// ```jai
// assert(U128.{ 1, 0 } << 64 == U128.{ 0, 1 });
// ```
// Sources: [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:223], [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:229]
operator << :: (a: U128, count: s64) -> U128 #no_aoc {
    assert(count >= 0 && count < 128, "a U128 shifts by 0 to 127 bits, not %", count);

    if count == 0 return a;
    if count >= 64 return .{ 0, a.low << (count - 64) };

    return .{ a.low << count, (a.high << count) | (a.low >> (64 - count)) };
}

// Shifts `a` right by `count` bits, filling with zeros. A count outside 0 to 127 stops the program.
//
// ```jai
// assert(U128.{ 0, 1 } >> 64 == U128.{ 1, 0 });
// ```
// Sources: [@mimhufford/adventofcode, 2019/22.jai:74], [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:224]
operator >> :: (a: U128, count: s64) -> U128 #no_aoc {
    assert(count >= 0 && count < 128, "a U128 shifts by 0 to 127 bits, not %", count);

    if count == 0 return a;
    if count >= 64 return .{ a.high >> (count - 64), 0 };

    return .{ (a.low >> count) | (a.high << (64 - count)), a.high >> count };
}

// Multiplies `a` by `b`. The product wraps around on overflow.
//
// ```jai
// assert(to_s128(-6) * to_s128(7) == to_s128(-42));
// ```
// Sources: [@mimhufford/adventofcode, 2019/22.jai:35], [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:1340]
operator * :: (a: S128, b: S128) -> S128 #no_aoc {
    high, low := multiply_64bits_with_overflow(a.low, b.low);
    cross := cast,no_check(u64) a.high * b.low + a.low * cast,no_check(u64) b.high;

    return .{ low, cast,no_check(s64) (high + cross) };
}

// Returns `a` negated. The smallest value negates to itself.
//
// ```jai
// assert(-to_s128(5) == to_s128(-5));
// ```
// Sources: [@mimhufford/adventofcode, 2015/2015.jai:10], [@konnortimmons1297/code_searcher, code_search.jai:820], [@qiekn/enigmash, src/main.jai:35]
operator - :: (a: S128) -> S128 #no_aoc {
    low := 0 - a.low;
    borrow: s64 = ifx a.low != 0 then 1 else 0;
    return .{ low, 0 - a.high - borrow };
}

// Shifts `a` left by `count` bits. A count outside 0 to 127 stops the program.
//
// ```jai
// assert(to_s128(1) << 64 == S128.{ 0, 1 });
// ```
// Sources: [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:223], [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:229]
operator << :: (a: S128, count: s64) -> S128 #no_aoc {
    assert(count >= 0 && count < 128, "an S128 shifts by 0 to 127 bits, not %", count);

    if count == 0 return a;
    if count >= 64 return .{ 0, cast,no_check(s64) (a.low << (count - 64)) };

    return .{ a.low << count, cast,no_check(s64) ((cast,no_check(u64) a.high << count) | (a.low >> (64 - count))) };
}

// Shifts `a` right by `count` bits, keeping its sign. A count outside 0 to 127 stops the program.
//
// ```jai
// assert(to_s128(-8) >> 1 == to_s128(-4));
// ```
// Sources: [@mimhufford/adventofcode, 2019/22.jai:74], [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:224]
operator >> :: (a: S128, count: s64) -> S128 #no_aoc {
    assert(count >= 0 && count < 128, "an S128 shifts by 0 to 127 bits, not %", count);

    if count == 0 return a;
    if count >= 64 return .{ cast,no_check(u64) (a.high >> (count - 64)), a.high >> 63 };

    return .{ (a.low >> count) | (cast,no_check(u64) a.high << (64 - count)), a.high >> count };
}

// Multiplies two 64-bit numbers without losing the top half: the 128-bit product comes back as `high` and `low`. This is
// one widening multiply on every target (`umulh` and `mul` on arm64, `mul` on x86-64), and the interpreter computes it with
// a 128-bit product.
//
// ```jai
// high, low := multiply_64bits_with_overflow(0xffffffffffffffff, 2);
// assert(high == 1 && low == 0xfffffffffffffffe);
// ```
// Sources: [@wz-wahffle/n64, src/cpu-instrs.jai:147], [@lunatoid/rematch, modules/Rematch/match.jai:856], [@daseinphaos/rematch, modules/Rematch/match.jai:915]
multiply_64bits_with_overflow :: (a: u64, b: u64) -> (high: u64, low: u64) #intrinsic;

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
    #if size_of(T) == 16 {
        return .{ cast,no_check(u64) a, cast,no_check(s64) (a >> 64) };
    } else #if !type_info(T).signed {
        // The top bit of an unsigned value is part of it, not a sign.
        return .{ cast,no_check(u64) a, 0 };
    } else {
        return .{ cast,no_check(u64) a, (cast,no_check(s64) a) >> 63 };
    }
}

// Divides `dividend` by `divisor`, rounding the quotient toward zero. The third result is `true` for a zero divisor and
// for the one overflowing case, the smallest value divided by -1; the others are then `S128_ERROR`.
// Sources: [@dlandahl/theos-2, kernel/time.jai:933]
signed_divide_with_remainder :: inline (dividend: S128, divisor: S128) -> quotient: S128, remainder: S128, overflow_or_divide_by_zero: bool #no_aoc {
    if dividend.low == 0 && dividend.high == -9223372036854775808 && divisor.low == 0xffffffffffffffff && divisor.high == -1 return S128_ERROR, S128_ERROR, true;

    a := U128.{ dividend.low, cast,no_check(u64) dividend.high };
    b := U128.{ divisor.low, cast,no_check(u64) divisor.high };

    if dividend.high < 0 a = negate_wide(a);
    if divisor.high < 0 b = negate_wide(b);

    if b.low == 0 && b.high == 0 return S128_ERROR, S128_ERROR, true;

    q, r := divide_magnitudes(a, b);
    if (dividend.high < 0) != (divisor.high < 0) q = negate_wide(q);
    if dividend.high < 0 r = negate_wide(r);

    return S128.{ q.low, cast,no_check(s64) q.high }, S128.{ r.low, cast,no_check(s64) r.high }, false;
}

// Divides `a` by `b`, rounding the quotient toward zero. A zero divisor stops the program as it does for every other
// integer type. The smallest value divided by -1 wraps to itself.
//
// ```jai
// assert(to_s128(-7) / to_s128(2) == to_s128(-3));
// ```
// Sources: [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:222]
operator / :: (a: S128, b: S128) -> S128 #no_aoc {
    if b.low == 0 && b.high == 0 divide_by_zero();
    if is_minimum_over_minus_one(a, b) return a;

    q := signed_divide_with_remainder(a, b);
    return q;
}

// Divides `a` by `b`. A zero divisor stops the program as it does for every other integer type.
//
// ```jai
// q := U128.{ 0, 1 } / U128.{ 2, 0 };
// assert(q.low == 0x8000000000000000 && q.high == 0);
// ```
// Sources: [@jai-ports/libwebm, src/cpp_transpiler_runtime.jai:222]
operator / :: (a: U128, b: U128) -> U128 #no_aoc {
    if b.low == 0 && b.high == 0 divide_by_zero();

    q := divide_magnitudes(a, b);
    return q;
}

#if CPU == .X64 {}

#scope_file

// Stops the program with the division check every integer division has: a 64-bit division by the zero that was read.
divide_by_zero :: () #no_aoc {
    one: u64 = 1;
    zero: u64 = 0;
    volatile_zero := *zero;
    result := one / volatile_zero.*;

    assert(result == 0);
}

is_minimum_over_minus_one :: (a: S128, b: S128) -> bool {
    return a.low == 0 && a.high == -9223372036854775808 && b.low == 0xffffffffffffffff && b.high == -1;
}

// The quotient and remainder of two unsigned values, `b` not zero: the divisor is shifted up under the dividend and
// taken off at each place it fits.
divide_magnitudes :: (a: U128, b: U128) -> quotient: U128, remainder: U128 #no_aoc {
    q: U128;
    r := a;
    shift := 0;
    d := b;

    while (d.high >> 63) == 0 {
        next := U128.{ d.low << 1, (d.high << 1) | (d.low >> 63) };

        if next.high > r.high || (next.high == r.high && next.low > r.low) break;

        d = next;
        shift += 1;
    }

    while shift >= 0 {
        if r.high > d.high || (r.high == d.high && r.low >= d.low) {
            borrow: u64 = ifx r.low < d.low then cast(u64) 1 else 0;

            r = .{ r.low - d.low, r.high - d.high - borrow };

            if shift >= 64 q.high |= (cast(u64) 1) << (shift - 64);
            else q.low |= (cast(u64) 1) << shift;
        }

        d = .{ (d.low >> 1) | (d.high << 63), d.high >> 1 };
        shift -= 1;
    }

    return q, r;
}

negate_wide :: (v: U128) -> U128 #no_aoc {
    low := 0 - v.low;
    high := ~v.high;
    if low == 0 high += 1;
    return .{ low, high };
}
