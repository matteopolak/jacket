// Round trips and invariants on every lane type and width, and lane operations against plain scalar
// loops, all on seeded pseudo-random inputs (a fixed xorshift sequence, so a failure repeats).
#import "Basic";
#import "Extensions/Testing";
Math :: #import "Math";
#import "Extensions/SIMD";

// ---- seeded inputs ----

rng_state: u64 = 0x9E37_79B9_7F4A_7C15;

// xorshift64* (Vigna, "An experimental exploration of Marsaglia's xorshift generators, scrambled").
next_bits :: () -> u64 {
    rng_state ^= rng_state >> 12;
    rng_state ^= rng_state << 25;
    rng_state ^= rng_state >> 27;
    return rng_state * 0x2545_F491_4F6C_DD1D;
}

seed :: (value: u64) {
    rng_state = value | 1;
}

is_float_lane :: ($T: Type) -> bool {
    return (cast(*Type_Info) T).type == .FLOAT;
}

is_signed_lane :: ($T: Type) -> bool {
    info := cast(*Type_Info) T;
    return info.type == .INTEGER && (cast(*Type_Info_Integer) info).signed;
}

// Any bit pattern for an integer; a finite value with some fraction, sometimes zero, for a float.
random_lane :: ($T: Type) -> T {
    #if is_float_lane(T) {
        roll := next_bits();
        if roll % 16 == 0 return 0;
        return cast(T) ((cast(float64) (cast(s64) (next_bits() % 40001) - 20000)) / 16.0);
    } else {
        bits := next_bits();
        if bits % 8 == 0 bits = (bits >> 8) % 7; // small values show up, too

        result: T;

        memcpy(*result, *bits, size_of(T));

        return result;
    }
}

// Any bit pattern at all, NaNs included: for tests that only move bytes.
random_bytes_lane :: ($T: Type) -> T {
    bits := next_bits();
    result: T;
    memcpy(*result, *bits, size_of(T));
    return result;
}

random_vector :: ($V: Type) -> V {
    result: V = ---;
    for 0..V.N - 1 result.lanes[it] = random_lane(V.T);
    return result;
}

bytes_equal :: (a: *$T, b: *T) -> bool {
    left := cast(*u8) a;
    right := cast(*u8) b;
    for 0..size_of(T) - 1 if left[it] != right[it] return false;
    return true;
}

// Whether two lane vectors hold the same bytes lane by lane, naming the first lane that differs.
expect_same :: (got: Vector($T, $N), want: Vector(T, N), what: string, loc := #caller_location) -> bool {
    for 0..N - 1 {
        if !bytes_equal(*got.lanes[it], *want.lanes[it]) {
            return expect(false, tprint("%: lane % of % is %, want %", what, it, N, got.lanes[it], want.lanes[it]), loc);
        }
    }

    return true;
}

// ---- memory ----

check_memory :: ($T: Type, $N: int) {
    V :: Vector(T, N);

    source: [N + 4] T;

    for 0..N + 3 source[it] = random_bytes_lane(T);

    from_array := load(V, source, 2);
    from_pointer := load(V, source.data + 3);

    for 0..N - 1 {
        expect(bytes_equal(*from_array.lanes[it], *source[2 + it]), tprint("load from an array: lane % of %", it, N));
        expect(bytes_equal(*from_pointer.lanes[it], *source[3 + it]), tprint("load from a pointer: lane % of %", it, N));
    }

    // A store leaves the lanes around it alone, whichever form wrote it.
    sentinel: [N + 6] T;
    for 0..N + 5 sentinel[it] = random_bytes_lane(T);

    out := sentinel;

    store(from_array, out, 3);

    for 0..N + 5 {
        want := ifx it >= 3 && it < 3 + N then *source[2 + it - 3] else *sentinel[it];
        expect(bytes_equal(*out[it], want), tprint("store at 3: slot % of %", it, N + 6));
    }

    out = sentinel;
    store(from_pointer, out.data + 1);

    for 0..N + 5 {
        want := ifx it >= 1 && it < 1 + N then *source[3 + it - 1] else *sentinel[it];
        expect(bytes_equal(*out[it], want), tprint("store to a pointer: slot % of %", it, N + 6));
    }

    // A byte vector loads from a string at any offset.
    #if T == u8 {
        text: string;
        text.data = source.data;
        text.count = N + 4;

        for start: 0..4 {
            from_text := load(V, text, start);

            for 0..N - 1 expect(from_text.lanes[it] == source[start + it], tprint("load from a string at %: lane % of %", start, it, N));
        }
    }

    // Every lane assignment changes that lane only.
    for lane: 0..N - 1 {
        changed := from_array;
        changed[lane] = source[0];

        for 0..N - 1 {
            want := ifx it == lane then *source[0] else *from_array.lanes[it];
            expect(bytes_equal(*changed.lanes[it], want), tprint("assigning lane % of %: lane %", lane, N, it));
        }
    }

    // splat and indices.
    spread := splat(V, source[1]);
    counting := indices(V);

    for 0..N - 1 {
        expect(bytes_equal(*spread.lanes[it], *source[1]), tprint("splat: lane % of %", it, N));
        expect(counting.lanes[it] == cast(T) it, tprint("indices: lane % of %", it, N));
    }

    // A partial load takes `count` lanes and fills the rest, for every count.
    for count: 0..N {
        partial := load_partial(V, source.data, count, source[1]);

        for 0..N - 1 {
            want := ifx it < count then *source[it] else *source[1];
            expect(bytes_equal(*partial.lanes[it], want), tprint("load_partial % of %: lane %", count, N, it));
        }

        zero_filled := load_partial(V, source.data, count);

        for count..N - 1 {
            zero: T = 0;
            expect(bytes_equal(*zero_filled.lanes[it], *zero), tprint("load_partial % of % with no fill: lane %", count, N, it));
        }
    }
}

// ---- rearranging ----

reverse_order :: ($N: int) -> [N] int {
    result: [N] int;
    for 0..N - 1 result[it] = N - 1 - it;
    return result;
}

rotate_order :: ($N: int, by: int) -> [N] int {
    result: [N] int;
    for 0..N - 1 result[it] = (it + by) % N;
    return result;
}

constant_order :: ($N: int, lane: int) -> [N] int {
    result: [N] int;
    for 0..N - 1 result[it] = lane;
    return result;
}

// Lane 2i from the first vector's lane i, lane 2i + 1 from the second's: PUNPCKLBW and Arm ZIP1.
// Only the first N / 2 lanes of each are used.
zip_low_order :: ($N: int) -> [N] int {
    result: [N] int;

    for 0..N / 2 - 1 {
        result[2 * it] = it;
        result[2 * it + 1] = N + it;
    }

    return result;
}

// Lane i from the concatenation of both, at an offset of `by`.
concatenated_order :: ($N: int, by: int) -> [N] int {
    result: [N] int;
    for 0..N - 1 result[it] = by + it;
    return result;
}

check_window :: ($T: Type, $N: int, $start: int, a: Vector(T, N), b: Vector(T, N)) {
    got := window(a, b, start);

    for 0..N - 1 {
        want := ifx start + it < N then *a.lanes[start + it] else *b.lanes[start + it - N];
        expect(bytes_equal(*got.lanes[it], want), tprint("window % of %: lane %", start, N, it));
    }
}

check_shape :: ($T: Type, $N: int) {
    V :: Vector(T, N);
    a: V = ---;
    b: V = ---;

    for 0..N - 1 {
        a.lanes[it] = random_bytes_lane(T);
        b.lanes[it] = random_bytes_lane(T);
    }

    reversed := reverse(a);

    for 0..N - 1 expect(bytes_equal(*reversed.lanes[it], *a.lanes[N - 1 - it]), tprint("reverse: lane % of %", it, N));

    expect_same(reverse(reversed), a, "reverse twice");

    by_shuffle := shuffle(a, #run reverse_order(N));

    expect_same(by_shuffle, reversed, "shuffle by the reverse order");
    expect_same(shuffle(by_shuffle, #run reverse_order(N)), a, "shuffle by the reverse order twice");
    expect_same(shuffle(a, #run rotate_order(N, 0)), a, "shuffle by the identity");

    rotated := shuffle(a, #run rotate_order(N, 1));

    for 0..N - 1 expect(bytes_equal(*rotated.lanes[it], *a.lanes[(it + 1) % N]), tprint("rotate by one: lane % of %", it, N));

    // N rotations by one come back to the start.
    again := a;
    for 1..N again = shuffle(again, #run rotate_order(N, 1));

    expect_same(again, a, "rotate by one N times");

    broadcast := shuffle(a, #run constant_order(N, N - 1));

    for 0..N - 1 expect(bytes_equal(*broadcast.lanes[it], *a.lanes[N - 1]), tprint("broadcast of the last lane: lane % of %", it, N));

    // Two inputs: the first N indices are `a`, the next N are `b`.
    expect_same(shuffle(a, b, #run concatenated_order(N, 0)), a, "two-input shuffle taking all of a");
    expect_same(shuffle(a, b, #run concatenated_order(N, N)), b, "two-input shuffle taking all of b");

    zipped := shuffle(a, b, #run zip_low_order(N));

    for 0..N / 2 - 1 {
        expect(bytes_equal(*zipped.lanes[2 * it], *a.lanes[it]) && bytes_equal(*zipped.lanes[2 * it + 1], *b.lanes[it]), tprint("zip of the low halves: pair % of %", it, N));
    }

    // Windows of the pair, as PALIGNR and Arm EXT make them.
    check_window(T, N, 0, a, b);
    check_window(T, N, 1, a, b);
    check_window(T, N, N / 2, a, b);
    check_window(T, N, N - 1, a, b);
    check_window(T, N, N, a, b);

    // Halves.
    low := low_half(a);
    high := high_half(a);

    for 0..N / 2 - 1 {
        expect(bytes_equal(*low.lanes[it], *a.lanes[it]) && bytes_equal(*high.lanes[it], *a.lanes[N / 2 + it]), tprint("halves: lane % of %", it, N));
    }

    expect_same(combine(low, high), a, "combine of the two halves");

    #if N * size_of(T) <= 32 {
        both := combine(a, b);

        expect_same(low_half(both), a, "low half of a combine");
        expect_same(high_half(both), b, "high half of a combine");

        for 0..N - 1 {
            expect(bytes_equal(*both.lanes[it], *a.lanes[it]) && bytes_equal(*both.lanes[N + it], *b.lanes[it]), tprint("combine: lane % of %", it, 2 * N));
        }
    }
}

// ---- masks ----

check_masks :: ($T: Type, $N: int) {
    V :: Vector(T, N);
    M :: Mask(T, N);
    Lane :: type_of(M.lanes[0]);
    full: u64 = ifx N == 64 then ~cast(u64) 0 else ((cast(u64) 1) << N) - 1;

    a: V = ---;
    b: V = ---;

    for 0..N - 1 {
        a.lanes[it] = random_bytes_lane(T);
        b.lanes[it] = random_bytes_lane(T);
    }

    for 0..31 {
        bits := next_bits() & full;
        other := next_bits() & full;

        if it == 0 bits = 0;
        if it == 1 bits = full;
        if it == 2 bits = 1;
        if it == 3 bits = (cast(u64) 1) << (N - 1);

        m := mask_from_bits(M, bits);
        n := mask_from_bits(M, other);

        expect(to_bits(m) == bits, tprint("to_bits of mask_from_bits % of %", bits, N));

        // Bits above the lanes are ignored.
        expect(to_bits(mask_from_bits(M, bits | ~full)) == bits, tprint("mask_from_bits ignores the bits above % lanes", N));

        expected_count := 0;
        first := -1;
        last := -1;

        for 0..N - 1 {
            set := (bits >> it) & 1 != 0;

            expect(m[it] == set, tprint("mask index % of % for %", it, N, bits));
            expect(m.lanes[it] == ifx set then ~cast(Lane) 0 else 0, tprint("mask lane % of % for % is all ones or all zeros", it, N, bits));

            if set {
                expected_count += 1;
                if first < 0 first = it;
                last = it;
            }
        }

        expect(count_true(m) == expected_count && first_true(m) == first && last_true(m) == last, tprint("count, first and last of %: % % %", bits, count_true(m), first_true(m), last_true(m)));
        expect(any(m) == (bits != 0) && all(m) == (bits == full) && none(m) == (bits == 0), tprint("any, all and none of % in % lanes", bits, N));
        expect(to_bits(~m) == (~bits & full), tprint("~ of % in % lanes", bits, N));
        expect(to_bits(m & n) == (bits & other) && to_bits(m | n) == (bits | other) && to_bits(m ^ n) == (bits ^ other), tprint("& | ^ of % and % in % lanes", bits, other, N));

        // Selecting by the opposite mask swaps the two sides.
        expect_same(select(~m, a, b), select(m, b, a), "select by the opposite mask");

        // A mask seen as a vector is all ones where it holds.
        seen := bitcast(Vector(Lane, N), m);

        for 0..N - 1 expect(seen.lanes[it] == (ifx (bits >> it) & 1 != 0 then ~cast(Lane) 0 else 0), tprint("bitcast of a mask: lane % of %", it, N));
    }

    expect_same(select(mask_from_bits(M, full), a, b), a, "select with every lane set");
    expect_same(select(mask_from_bits(M, 0), a, b), b, "select with no lane set");
}

// ---- lanes against scalar loops ----

// x + y, x - y and x * y wrapped to the lane's width, through 64-bit arithmetic that cannot trap.
wrap_add :: (x: $T, y: T) -> T {
    return cast,trunc(T) ((cast,no_check(u64) x) + (cast,no_check(u64) y));
}

wrap_sub :: (x: $T, y: T) -> T {
    return cast,trunc(T) ((cast,no_check(u64) x) - (cast,no_check(u64) y));
}

wrap_mul :: (x: $T, y: T) -> T {
    return cast,trunc(T) ((cast,no_check(u64) x) * (cast,no_check(u64) y));
}

// The smallest and largest value of an integer type.
lowest :: ($T: Type) -> T {
    #if is_signed_lane(T) return cast,no_check(T) ((cast(u64) 1) << (size_of(T) * 8 - 1));
    else return 0;
}

highest :: ($T: Type) -> T {
    #if is_signed_lane(T) return cast,no_check(T) (((cast(u64) 1) << (size_of(T) * 8 - 1)) - 1);
    else return ~cast(T) 0;
}

// x + y clamped to the range of T, from comparisons that cannot overflow.
clamped_add :: (x: $T, y: T) -> T {
    #if is_signed_lane(T) {
        if y > 0 && x > highest(T) - y return highest(T);
        if y < 0 && x < lowest(T) - y return lowest(T);
        return x + y;
    } else {
        if x > highest(T) - y return highest(T);
        return x + y;
    }
}

clamped_sub :: (x: $T, y: T) -> T {
    #if is_signed_lane(T) {
        if y < 0 && x > highest(T) + y return highest(T);
        if y > 0 && x < lowest(T) + y return lowest(T);
        return x - y;
    } else {
        if y > x return 0;
        return x - y;
    }
}

check_integer_loops :: ($T: Type, $N: int) {
    V :: Vector(T, N);
    bits := size_of(T) * 8;

    for 1..24 {
        a := random_vector(V);
        b := random_vector(V);

        // Make the saturating edges likely: some lanes at the extremes.
        for 0..N - 1 {
            if next_bits() % 5 == 0 a.lanes[it] = highest(T);
            if next_bits() % 5 == 0 b.lanes[it] = lowest(T);
            if next_bits() % 7 == 0 b.lanes[it] = a.lanes[it];
        }

        sum: V = ---;
        difference: V = ---;
        product: V = ---;
        smaller: V = ---;
        larger: V = ---;
        sat_sum: V = ---;
        sat_difference: V = ---;
        both: V = ---;
        either: V = ---;
        differing: V = ---;
        negated: V = ---;
        flipped: V = ---;

        for 0..N - 1 {
            x, y := a.lanes[it], b.lanes[it];

            sum.lanes[it] = wrap_add(x, y);
            difference.lanes[it] = wrap_sub(x, y);
            product.lanes[it] = wrap_mul(x, y);
            smaller.lanes[it] = ifx x < y then x else y;
            larger.lanes[it] = ifx x > y then x else y;
            sat_sum.lanes[it] = clamped_add(x, y);
            sat_difference.lanes[it] = clamped_sub(x, y);
            both.lanes[it] = x & y;
            either.lanes[it] = x | y;
            differing.lanes[it] = x ^ y;
            negated.lanes[it] = wrap_sub(cast(T) 0, x);
            flipped.lanes[it] = ~x;
        }

        expect_same(a + b, sum, "a + b");
        expect_same(a - b, difference, "a - b");
        expect_same(a * b, product, "a * b");
        expect_same(min(a, b), smaller, "min");
        expect_same(max(a, b), larger, "max");
        expect_same(saturating_add(a, b), sat_sum, "saturating_add");
        expect_same(saturating_sub(a, b), sat_difference, "saturating_sub");
        expect_same(a & b, both, "&");
        expect_same(a | b, either, "|");
        expect_same(a ^ b, differing, "^");
        expect_same(-a, negated, "negate");
        expect_same(~a, flipped, "~");

        // The scalar forms apply the scalar to every lane.
        s := b.lanes[0];

        expect_same(a + s, a + splat(V, s), "a + scalar");
        expect_same(s + a, a + splat(V, s), "scalar + a");
        expect_same(a - s, a - splat(V, s), "a - scalar");
        expect_same(s - a, splat(V, s) - a, "scalar - a");
        expect_same(a * s, a * splat(V, s), "a * scalar");
        expect_same(a & s, a & splat(V, s), "a & scalar");

        // Division by a scalar and of a scalar, lane by lane (the divisors are never zero or -1).
        small := cast(T) (1 + next_bits() % 100);
        quotients: V = ---;

        for 0..N - 1 quotients.lanes[it] = a.lanes[it] / small;

        expect_same(a / small, quotients, "a / scalar");

        // A scalar over a vector: the vector's lanes are 1 to N, which fit every type here.
        counting_up := indices(V) + 1;
        over: V = ---;

        for 0..N - 1 over.lanes[it] = small / counting_up.lanes[it];

        expect_same(small / counting_up, over, "scalar / a");

        // Shifts by every count from 0 to twice the width, which wrap at the width.
        count := cast(int) (next_bits() % (2 * cast(u64) bits + 1));
        wrapped := count & (bits - 1);
        shifted_left: V = ---;
        shifted_right: V = ---;

        for 0..N - 1 {
            x := a.lanes[it];
            shifted_left.lanes[it] = x << wrapped;
            shifted_right.lanes[it] = x >> wrapped;
        }

        expect_same(a << count, shifted_left, tprint("<< %", count));
        expect_same(a >> count, shifted_right, tprint(">> %", count));

        // Reductions.
        total: T = 0;
        low := a.lanes[0];
        high := a.lanes[0];
        every := a.lanes[0];
        any_bit := a.lanes[0];
        parity := a.lanes[0];

        for 0..N - 1 {
            total = wrap_add(total, a.lanes[it]);
            if a.lanes[it] < low low = a.lanes[it];
            if a.lanes[it] > high high = a.lanes[it];

            if it > 0 {
                every &= a.lanes[it];
                any_bit |= a.lanes[it];
                parity ^= a.lanes[it];
            }
        }

        expect(reduce_add(a) == total && reduce_min(a) == low && reduce_max(a) == high, tprint("reduce_add/min/max of %", a.lanes));
        expect(reduce_and(a) == every && reduce_or(a) == any_bit && reduce_xor(a) == parity, tprint("reduce_and/or/xor of %", a.lanes));

        // Comparisons as a bit per lane.
        eq_bits, lt_bits, ge_bits: u64;

        for 0..N - 1 {
            if a.lanes[it] == b.lanes[it] eq_bits |= (cast(u64) 1) << it;
            if a.lanes[it] < b.lanes[it] lt_bits |= (cast(u64) 1) << it;
            if a.lanes[it] >= b.lanes[it] ge_bits |= (cast(u64) 1) << it;
        }

        expect(to_bits(eq(a, b)) == eq_bits && to_bits(lt(a, b)) == lt_bits && to_bits(ge(a, b)) == ge_bits, tprint("comparisons of %", a.lanes));
        expect(to_bits(ne(a, b)) == (~eq_bits & (ifx N == 64 then ~cast(u64) 0 else ((cast(u64) 1) << N) - 1)), "ne is the complement of eq");
        expect(to_bits(le(a, b)) == (lt_bits | eq_bits) && to_bits(gt(a, b)) == (~(lt_bits | eq_bits) & (ifx N == 64 then ~cast(u64) 0 else ((cast(u64) 1) << N) - 1)), "le and gt from lt and eq");
    }
}

check_float_loops :: ($T: Type, $N: int) {
    V :: Vector(T, N);

    for 1..24 {
        a := random_vector(V);
        b := random_vector(V);
        divisor: V = ---;

        for 0..N - 1 divisor.lanes[it] = ifx b.lanes[it] == 0 then cast(T) 1 else b.lanes[it];

        positive := abs(a);

        sum: V = ---;
        difference: V = ---;
        product: V = ---;
        quotient: V = ---;
        smaller: V = ---;
        larger: V = ---;
        roots: V = ---;
        negated: V = ---;
        eq_bits, lt_bits: u64;
        total: T = 0;

        for 0..N - 1 {
            x, y := a.lanes[it], b.lanes[it];

            sum.lanes[it] = x + y;
            difference.lanes[it] = x - y;
            product.lanes[it] = x * y;
            quotient.lanes[it] = x / divisor.lanes[it];
            smaller.lanes[it] = ifx x < y then x else y;
            larger.lanes[it] = ifx x > y then x else y;
            roots.lanes[it] = Math.sqrt(positive.lanes[it]);
            negated.lanes[it] = -x;
            total += x;

            if x == y eq_bits |= (cast(u64) 1) << it;
            if x < y lt_bits |= (cast(u64) 1) << it;
        }

        expect_same(a + b, sum, "a + b");
        expect_same(a - b, difference, "a - b");
        expect_same(a * b, product, "a * b");
        expect_same(a / divisor, quotient, "a / b");
        expect_same(min(a, b), smaller, "min");
        expect_same(max(a, b), larger, "max");
        expect_same(sqrt(positive), roots, "sqrt");
        expect_same(-a, negated, "negate");
        scaled: V = ---;
        over: V = ---;

        for 0..N - 1 {
            scaled.lanes[it] = a.lanes[it] / divisor.lanes[0];
            over.lanes[it] = divisor.lanes[0] / divisor.lanes[it];
        }

        expect_same(a / divisor.lanes[0], scaled, "a / scalar");
        expect_same(divisor.lanes[0] / divisor, over, "scalar / a");
        expect(reduce_add(a) == total, "reduce_add adds the lanes in order");
        expect(to_bits(eq(a, b)) == eq_bits && to_bits(lt(a, b)) == lt_bits, tprint("comparisons of %", a.lanes));

        // abs is the value without its sign, so every lane is at least zero.
        for 0..N - 1 expect(positive.lanes[it] >= 0 && (positive.lanes[it] == a.lanes[it] || positive.lanes[it] == -a.lanes[it]), tprint("abs of %", a.lanes[it]));
    }
}

calls :: (name: string, type: string, most: int) -> string {
    text := "";
    n := 2;

    while n <= most {
        text = tprint("%1%2(%3, %4);\n", text, name, type, n);
        n *= 2;
    }

    return text;
}

u8_invariants :: () {
    seed(1);
    #insert #run calls("check_memory", "u8", 64);
    #insert #run calls("check_shape", "u8", 64);
    #insert #run calls("check_masks", "u8", 64);
    #insert #run calls("check_integer_loops", "u8", 64);
} @test

s8_invariants :: () {
    seed(2);
    #insert #run calls("check_memory", "s8", 64);
    #insert #run calls("check_shape", "s8", 64);
    #insert #run calls("check_masks", "s8", 64);
    #insert #run calls("check_integer_loops", "s8", 64);
} @test

u16_invariants :: () {
    seed(3);
    #insert #run calls("check_memory", "u16", 32);
    #insert #run calls("check_shape", "u16", 32);
    #insert #run calls("check_masks", "u16", 32);
    #insert #run calls("check_integer_loops", "u16", 32);
} @test

s16_invariants :: () {
    seed(4);
    #insert #run calls("check_memory", "s16", 32);
    #insert #run calls("check_shape", "s16", 32);
    #insert #run calls("check_masks", "s16", 32);
    #insert #run calls("check_integer_loops", "s16", 32);
} @test

u32_invariants :: () {
    seed(5);
    #insert #run calls("check_memory", "u32", 16);
    #insert #run calls("check_shape", "u32", 16);
    #insert #run calls("check_masks", "u32", 16);
    #insert #run calls("check_integer_loops", "u32", 16);
} @test

s32_invariants :: () {
    seed(6);
    #insert #run calls("check_memory", "s32", 16);
    #insert #run calls("check_shape", "s32", 16);
    #insert #run calls("check_masks", "s32", 16);
    #insert #run calls("check_integer_loops", "s32", 16);
} @test

u64_invariants :: () {
    seed(7);
    #insert #run calls("check_memory", "u64", 8);
    #insert #run calls("check_shape", "u64", 8);
    #insert #run calls("check_masks", "u64", 8);
    #insert #run calls("check_integer_loops", "u64", 8);
} @test

s64_invariants :: () {
    seed(8);
    #insert #run calls("check_memory", "s64", 8);
    #insert #run calls("check_shape", "s64", 8);
    #insert #run calls("check_masks", "s64", 8);
    #insert #run calls("check_integer_loops", "s64", 8);
} @test

f32_invariants :: () {
    seed(9);
    #insert #run calls("check_memory", "float32", 16);
    #insert #run calls("check_shape", "float32", 16);
    #insert #run calls("check_masks", "float32", 16);
    #insert #run calls("check_float_loops", "float32", 16);
} @test

f64_invariants :: () {
    seed(10);
    #insert #run calls("check_memory", "float64", 8);
    #insert #run calls("check_shape", "float64", 8);
    #insert #run calls("check_masks", "float64", 8);
    #insert #run calls("check_float_loops", "float64", 8);
} @test
