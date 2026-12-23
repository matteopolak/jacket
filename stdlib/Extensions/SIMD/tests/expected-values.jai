// Every lane type against values computed in Python by tools/conformance/stdlib/simd.py, which
// `jacket test` runs into the output directory. The values are bit patterns: integer arithmetic
// reduced to the lane width, IEEE 754 binary32 and binary64 for floats (a NaN result only has to be
// a NaN), saturation as in Intel's PADDSB, PADDUSB, PSUBSB and PSUBUSB, and the Arm TBL and
// WebAssembly i8x16.swizzle lookup, where an index of 16 or more gives 0.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/SIMD";
Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

// `cases` rows of the widest vector of the type (64 bytes), one array per result. A narrower vector
// uses the first lanes of each row. The comparison, reduction and counting results are for each
// width from 2 lanes up, then each case.
Lane_Data :: struct($T: Type, $B: Type) {
    cases: int;
    shift_counts: [] int;
    a, b, divisor: [] B;
    sum, difference, product, negated, quotient, minimum, maximum, absolute, sqrt: [] B;
    sat_add, sat_sub, bit_and, bit_or, bit_xor, bit_not, shl, shr, sel: [] B;
    red_add, red_min, red_max, red_and, red_or, red_xor: [] B;
    cmp, sel_bits: [] u64;
    lt_count, lt_first, lt_last: [] int;
}

#insert #run,host Env_Output_File.read_entire_file(Env_Output.output_path("simd-conformance/expected.jai"));

float_lanes :: ($T: Type) -> bool {
    return (cast(*Type_Info) T).type == .FLOAT;
}

signed_lanes :: ($T: Type) -> bool {
    info := cast(*Type_Info) T;
    return info.type == .INTEGER && (cast(*Type_Info_Integer) info).signed;
}

hex :: (x: u64) -> string {
    return tprint("0x%", formatInt(x, base = 16));
}

is_nan_pattern :: (pattern: u64, size: int) -> bool {
    if size == 4 return (pattern & 0x7F80_0000) == 0x7F80_0000 && (pattern & 0x7F_FFFF) != 0;
    return (pattern & 0x7FF0_0000_0000_0000) == 0x7FF0_0000_0000_0000 && (pattern & 0xF_FFFF_FFFF_FFFF) != 0;
}

// Whether `got` has the bits `want`, or both are NaNs.
lane_ok :: (got: $T, want: $B) -> bool {
    #if float_lanes(T) {
        if is_nan_pattern(cast(u64) want, size_of(T)) return got != got;
    }

    return (cast(*B) *got).* == want;
}

// Lanes of `got` against `want[offset...]`; reports the first that differs.
lanes_match :: (got: Vector($T, $N), want: [] $B, offset: int, what: string, nth: int) -> bool {
    for 0..N - 1 {
        if !lane_ok(got.lanes[it], want[offset + it]) {
            return expect(false, tprint("% case % lane % of %: got %, want %", what, nth, it, N, hex(cast(u64) (cast(*B) *got.lanes[it]).*), hex(cast(u64) want[offset + it])));
        }
    }

    return true;
}

from_bits :: ($V: Type, bits: [] $B) -> V {
    return load(V, cast(*V.T) bits.data);
}

same_bits :: (got: Vector($T, $N), want: [] $B, what: string) {
    lanes_match(got, want, 0, what, 0);
}

row :: ($V: Type, data: [] $B, nth: int) -> V {
    return load(V, cast(*V.T) (data.data + nth * (64 / size_of(V.T))));
}

// One lane against a pattern, for the reductions.
check_one :: (got: $T, want: $B, what: string, nth: int, width: int) -> bool {
    return expect(lane_ok(got, want), tprint("% case % of % lanes: got %, want %", what, nth, width, hex(cast(u64) (cast(*B) *got).*), hex(cast(u64) want)));
}

check_width :: ($T: Type, $B: Type, $N: int, d: Lane_Data(T, B), w: int) {
    V :: Vector(T, N);
    M :: Mask(T, N);
    NB :: 64 / size_of(T);
    widths :: #run count_widths(NB);
    full: u64 = ifx N == 64 then ~cast(u64) 0 else ((cast(u64) 1) << N) - 1;
    shift_cases := min_int(8, d.cases);

    for c: 0..d.cases - 1 {
        a := row(V, d.a, c);
        b := row(V, d.b, c);
        at := c * NB;

        if !lanes_match(a + b, d.sum, at, "+", c) return;
        if !lanes_match(a - b, d.difference, at, "-", c) return;
        if !lanes_match(a * b, d.product, at, "*", c) return;
        if !lanes_match(-a, d.negated, at, "negate", c) return;
        if !lanes_match(min(a, b), d.minimum, at, "min", c) return;
        if !lanes_match(max(a, b), d.maximum, at, "max", c) return;
        if !lanes_match(a / row(V, d.divisor, c), d.quotient, at, "/", c) return;

        #if float_lanes(T) {
            if !lanes_match(abs(a), d.absolute, at, "abs", c) return;
            if !lanes_match(sqrt(a), d.sqrt, at, "sqrt", c) return;
        } else {
            #if signed_lanes(T) {
                if !lanes_match(abs(a), d.absolute, at, "abs", c) return;
            }

            if !lanes_match(saturating_add(a, b), d.sat_add, at, "saturating_add", c) return;
            if !lanes_match(saturating_sub(a, b), d.sat_sub, at, "saturating_sub", c) return;
            if !lanes_match(a & b, d.bit_and, at, "&", c) return;
            if !lanes_match(a | b, d.bit_or, at, "|", c) return;
            if !lanes_match(a ^ b, d.bit_xor, at, "^", c) return;
            if !lanes_match(~a, d.bit_not, at, "~", c) return;
        }

        // Comparisons: one bit per lane, from the same numbers the Python used.
        names :: string.["eq", "ne", "lt", "le", "gt", "ge"];
        masks := M.[eq(a, b), ne(a, b), lt(a, b), le(a, b), gt(a, b), ge(a, b)];

        for op: 0..5 {
            want := d.cmp[(op * widths + w) * d.cases + c];
            bits := to_bits(masks[op]);

            if !expect(bits == want, tprint("% case % of % lanes: to_bits is %, want %", names[op], c, N, hex(bits), hex(want))) return;
            if !expect(count_true(masks[op]) == bit_count(want), tprint("% case %: count_true", names[op], c)) return;

            for 0..N - 1 {
                lane_set := (want >> it) & 1 != 0;
                lane_bits := masks[op].lanes[it];
                if !expect(masks[op][it] == lane_set && lane_bits == ifx lane_set then ~cast(type_of(lane_bits)) 0 else 0, tprint("% case % lane %: mask lane is %", names[op], c, it, lane_bits)) return;
            }

            any_want := want != 0;
            all_want := want == full;

            if !expect(any(masks[op]) == any_want && all(masks[op]) == all_want && none(masks[op]) == !any_want, tprint("% case %: any/all/none of %", names[op], c, hex(want))) return;
        }

        lt_at := w * d.cases + c;
        less := masks[2];

        if !expect(count_true(less) == d.lt_count[lt_at] && first_true(less) == d.lt_first[lt_at] && last_true(less) == d.lt_last[lt_at], tprint("lt case % of % lanes: count % first % last %, want % % %", c, N, count_true(less), first_true(less), last_true(less), d.lt_count[lt_at], d.lt_first[lt_at], d.lt_last[lt_at])) return;

        // select by a mask built from bits (the bits above N are ignored), and by all and no lanes.
        pattern := d.sel_bits[c];
        chosen := mask_from_bits(M, pattern);

        if !expect(to_bits(chosen) == (pattern & full), tprint("mask_from_bits case %: to_bits %", c, hex(to_bits(chosen)))) return;
        if !lanes_match(select(chosen, a, b), d.sel, at, "select", c) return;
        if !lanes_match(select(mask_from_bits(M, ~cast(u64) 0), a, b), d.a, at, "select with every lane set", c) return;
        if !lanes_match(select(mask_from_bits(M, 0), a, b), d.b, at, "select with no lane set", c) return;

        // Reductions.
        at_width := w * d.cases + c;

        if !check_one(reduce_add(a), d.red_add[at_width], "reduce_add", c, N) return;
        if !check_one(reduce_min(a), d.red_min[at_width], "reduce_min", c, N) return;
        if !check_one(reduce_max(a), d.red_max[at_width], "reduce_max", c, N) return;

        #if !float_lanes(T) {
            if !check_one(reduce_and(a), d.red_and[at_width], "reduce_and", c, N) return;
            if !check_one(reduce_or(a), d.red_or[at_width], "reduce_or", c, N) return;
            if !check_one(reduce_xor(a), d.red_xor[at_width], "reduce_xor", c, N) return;
        }
    }

    #if !float_lanes(T) {
        // Shifts by counts below, at and above the lane width, and negative.
        for count, k: d.shift_counts for c : 0..shift_cases - 1 {
            a := row(V, d.a, c);
            at := (k * shift_cases + c) * NB;

            if !lanes_match(a << count, d.shl, at, tprint("<< %", count), c) return;
            if !lanes_match(a >> count, d.shr, at, tprint(">> %", count), c) return;
        }
    }
}

min_int :: (a: int, b: int) -> int {
    return ifx a < b then a else b;
}

// How many vector widths from 2 lanes up to `most` lanes there are.
count_widths :: (most: int) -> int {
    count := 0;
    n := 2;

    while n <= most {
        count += 1;
        n *= 2;
    }

    return count;
}

check_type :: ($T: Type, $B: Type, d: Lane_Data(T, B)) {
    NB :: 64 / size_of(T);

    check_width(T, B, 2, d, 0);
    check_width(T, B, 4, d, 1);
    #if NB >= 8 check_width(T, B, 8, d, 2);
    #if NB >= 16 check_width(T, B, 16, d, 3);
    #if NB >= 32 check_width(T, B, 32, d, 4);
    #if NB >= 64 check_width(T, B, 64, d, 5);
}

lanes_u8 :: () {
    check_type(u8, u8, U8_DATA);
} @test
lanes_s8 :: () {
    check_type(s8, u8, S8_DATA);
} @test
lanes_u16 :: () {
    check_type(u16, u16, U16_DATA);
} @test
lanes_s16 :: () {
    check_type(s16, u16, S16_DATA);
} @test
lanes_u32 :: () {
    check_type(u32, u32, U32_DATA);
} @test
lanes_s32 :: () {
    check_type(s32, u32, S32_DATA);
} @test
lanes_u64 :: () {
    check_type(u64, u64, U64_DATA);
} @test
lanes_s64 :: () {
    check_type(s64, u64, S64_DATA);
} @test
// Linux starts a 64-bit PowerPC program with AltiVec taking subnormal `float32` lanes for zero, and the values have some.
#if ARCHITECTURE != .POWERPC64 {
    lanes_f32 :: () {
        check_type(float32, u32, F32_DATA);
    } @test
}

lanes_f64 :: () {
    check_type(float64, u64, F64_DATA);
} @test

// Eight lanes at a time from `source` converted to `D`, against the patterns Python gives.
check_convert :: ($S: Type, $SB: Type, $D: Type, $DB: Type, source: [] SB, want: [] DB, what: string) {
    for 0..source.count / 8 - 1 {
        v := load(Vector(S, 8), cast(*S) (source.data + it * 8));
        if !lanes_match(convert(Vector(D, 8), v), want, it * 8, what, it) return;
    }
}

conversions :: () {
    verify_conversions();
} @test

shuffles :: () {
    verify_shuffles();
} @test

// A 16-byte table lookup at every width: an index of 16 or more gives 0, and each 16 bytes of a
// wide vector use the same table.
lookup_at :: ($N: int) {
    table := load(u8x16, LOOKUP_TABLE);

    for start: 0..LOOKUP_INDICES.count / N - 1 {
        got := lookup(table, load(Vector(u8, N), LOOKUP_INDICES, start * N));
        if !lanes_match(got, LOOKUP_WANT, start * N, "lookup", start) return;
    }
}

lookups :: () {
    lookup_at(2);
    lookup_at(4);
    lookup_at(8);
    lookup_at(16);
    lookup_at(32);
    lookup_at(64);
} @test

bit_counts :: () {
    for BIT_VALUES {
        expect_equal(bit_count(it), BIT_POPCOUNT[it_index], tprint("bit_count %", hex(it)));
        expect_equal(leading_zeros(it), BIT_LEADING[it_index], tprint("leading_zeros %", hex(it)));
        expect_equal(trailing_zeros(it), BIT_TRAILING[it_index], tprint("trailing_zeros %", hex(it)));
    }
} @test
