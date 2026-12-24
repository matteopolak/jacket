// Every element-wise vector operation on every lane type and vector width, over values at the
// edges of each type. Each line is one operation and type with a hash of every result lane;
// `crates/jaic-cli/tests/native/vector_ops.rs` compares the lines of each backend with the
// interpreter's.
//
// Ours: jaic's vector instructions against its interpreter.
#import "Basic";
SIMD :: #import "Extensions/SIMD";

using SIMD;

hash: u64;

// FNV-1a over the lanes' bits. A NaN that arithmetic made may differ in sign and payload, so
// `add_result` folds every NaN to one.
mix :: (bits: u64) {
    hash = (hash ^ bits) * 0x100_0000_01b3;
}

add_result :: (v: *Vector($T, $N), nans_as_written := true) {
    for 0..N - 1 {
        x := v.lanes[it];

        #if T == float32 {
            if !nans_as_written && x != x {
                mix(0x7fc0_0000);
                continue;
            }

            mix((cast(*u32) *x).*);
        } else #if T == float64 {
            if !nans_as_written && x != x {
                mix(0x7ff8_0000_0000_0000);
                continue;
            }

            mix((cast(*u64) *x).*);
        } else #if T == u8 || T == s8 {
            mix((cast(*u8) *x).*);
        } else #if T == u16 || T == s16 {
            mix((cast(*u16) *x).*);
        } else #if T == u32 || T == s32 {
            mix((cast(*u32) *x).*);
        } else {
            mix((cast(*u64) *x).*);
        }
    }
}

add_mask :: (m: Mask($T, $N)) {
    for 0..N - 1 mix(cast(u64) m.lanes[it]);
}

// The values each lane type is tried with: its limits and what lies next to them.
values :: ($T: Type) -> [] T {
    #if T == float32 || T == float64 {
        zero: T = 0;
        one: T = 1;
        negative_zero := -zero;
        infinity := one / zero;
        // Written by their bits: what `zero / zero` gives differs between a processor and
        // a compiler's constant folding.
        nan, other_nan: T = ---;

        #if T == float32 {
            (cast(*u32) *nan).* = 0x7fc0_0000;
            (cast(*u32) *other_nan).* = 0xffc0_0001;
        } else {
            (cast(*u64) *nan).* = 0x7ff8_0000_0000_0000;
            (cast(*u64) *other_nan).* = 0xfff8_0000_0000_0001;
        }

        tiny: T = xx 1.0e-40;
        big: T = xx 3.0e38;
        list := T.[zero, negative_zero, one, -one, 1.5, -2.5, infinity, -infinity, nan, other_nan, tiny, -tiny, big, -big, 16777216, 0.1];
    } else {
        list: [16] T;
        half := cast,trunc(T) (cast(u64) 1 << (size_of(T) * 8 - 1));

        list[0] = 0;
        list[1] = 1;
        list[2] = 2;
        list[3] = cast,trunc(T) -1;
        list[4] = half;
        list[5] = cast,trunc(T) (cast,trunc(u64) half - 1);
        list[6] = cast,trunc(T) (cast,trunc(u64) half + 1);
        list[7] = cast,trunc(T) -2;
        list[8] = cast,trunc(T) 0x5555_5555_5555_5555;
        list[9] = cast,trunc(T) 0xaaaa_aaaa_aaaa_aaaa;
        list[10] = 3;
        list[11] = 100;
        list[12] = cast,trunc(T) 0x0123_4567_89ab_cdef;
        list[13] = cast,trunc(T) 0xfedc_ba98_7654_3210;
        list[14] = 127;
        list[15] = cast,trunc(T) 128;
    }

    result: [..] T;

    for list array_add(*result, it);

    return result;
}

// This program's own lane procedures, with the second operand a scalar.
add_scalar :: (a: Vector($T, $N), b: T) -> Vector(T, N) #no_aoc {
    result: Vector(T, N) = ---;
    for 0..N - 1 result.lanes[it] = a.lanes[it] + b;
    return result;
}

multiply_scalar :: (a: Vector($T, $N), b: T) -> Vector(T, N) #no_aoc {
    result: Vector(T, N) = ---;
    for 0..N - 1 result.lanes[it] = a.lanes[it] * b;
    return result;
}

less_scalar :: (a: Vector($T, $N), b: T) -> Mask(T, N) {
    result: Mask(T, N) = ---;
    for 0..N - 1 result.lanes[it] = ifx a.lanes[it] < b then ~cast(type_of(result.lanes[0])) 0 else 0;
    return result;
}

check :: ($V: Type) {
    T :: V.T;
    N :: V.N;
    Float :: T == float32 || T == float64;
    list := values(T);

    line :: (name: string) #expand {
        print("% x% % %\n", T, N, name, formatInt(hash, base = 16));
    }

    sums, products, differences, least, most, splats, comparisons, scalars, bits: u64;

    keep :: (into: *u64, v: *Vector($T, $N), nans_as_written := true) {
        hash = into.*;
        add_result(v, nans_as_written);
        into.* = hash;
    }

    keep_mask :: (into: *u64, m: Mask($T, $N)) {
        hash = into.*;
        add_mask(m);
        into.* = hash;
    }

    // Every pair of values meets in some lane.
    for round: 0..list.count * list.count / N {
        a, b: V = ---;

        for 0..N - 1 {
            pair := (round * N + it) % (list.count * list.count);
            a.lanes[it] = list[pair / list.count];
            b.lanes[it] = list[pair % list.count];
        }

        s := a + b;

        keep(*sums, *s, false);
        d := a - b;

        keep(*differences, *d, false);
        p := a * b;

        keep(*products, *p, false);
        lo := SIMD.min(a, b);

        keep(*least, *lo);
        hi := SIMD.max(a, b);

        keep(*most, *hi);
        x := splat(V, b.lanes[0]);

        keep(*splats, *x);

        keep_mask(*comparisons, eq(a, b));
        keep_mask(*comparisons, ne(a, b));
        keep_mask(*comparisons, lt(a, b));
        keep_mask(*comparisons, le(a, b));
        keep_mask(*comparisons, gt(a, b));
        keep_mask(*comparisons, ge(a, b));

        t := add_scalar(a, b.lanes[1 % N]);

        keep(*scalars, *t, false);
        u := multiply_scalar(a, b.lanes[0]);

        keep(*scalars, *u, false);
        keep_mask(*scalars, less_scalar(a, b.lanes[0]));

        // The result written over an operand, and one vector as both operands.
        c := a;
        c = c + b;
        keep(*sums, *c, false);
        c = c - c;
        keep(*differences, *c, false);

        #if !Float {
            and_ := a & b;

            keep(*bits, *and_);
            or_ := a | b;

            keep(*bits, *or_);
            xor_ := a ^ b;

            keep(*bits, *xor_);
            not_ := ~a;

            keep(*bits, *not_);
        }
    }

    hash = sums;
    line("add");
    hash = differences;
    line("sub");
    hash = products;
    line("mul");
    hash = least;
    line("min");
    hash = most;
    line("max");
    hash = splats;
    line("splat");
    hash = comparisons;
    line("compare");
    hash = scalars;
    line("scalar");
    hash = bits;
    line("bits");
}

// The table lookup and the bit per lane of byte vectors.
check_bytes :: ($V: Type) {
    N :: V.N;
    table: u8x16;

    for 0..15 table.lanes[it] = cast,trunc(u8) (200 - it * 13);

    looked, masked: u64 = 0, 0;

    // Every index byte, so those from 16 up to 255 too.
    for round: 0..255 / N {
        indices: V = ---;

        for 0..N - 1 indices.lanes[it] = cast,trunc(u8) (round * N + it * 3);

        r := lookup(table, indices);

        hash = looked;
        add_result(*r);
        looked = hash;

        hash = masked;
        mix(to_bits(lt(indices, r)));
        mix(to_bits(eq(indices, splat(V, indices.lanes[N - 1]))));
        masked = hash;
    }

    print("u8x% lookup %\n", N, formatInt(looked, base = 16));
    print("u8x% to_bits %\n", N, formatInt(masked, base = 16));
}

// A vector that is not aligned, up against the end of its allocation.
unaligned :: () {
    bytes: [65] u8;

    for 0..64 bytes[it] = cast,trunc(u8) (it * 7);

    a := cast(*Vector(u32, 4)) *bytes[49];
    r := a.* + a.*;

    hash = 0;
    add_result(*r);
    print("unaligned %\n", formatInt(hash, base = 16));
    a.* = r;
    hash = 0;
    for bytes mix(it);

    print("unaligned store %\n", formatInt(hash, base = 16));
}

// A long run of operations chosen by a fixed generator, each feeding later ones, with scalars
// alive across them.
chain :: ($V: Type) {
    T :: V.T;
    N :: V.N;
    Float :: T == float32 || T == float64;
    list := values(T);
    pool: [8] V;
    state: u64 = 0x2545_F491_4F6C_DD1D;

    next :: (bound: int) -> int #expand {
        `state ^= `state << 13;
        `state ^= `state >> 7;
        `state ^= `state << 17;

        return cast(int) (`state % cast(u64) bound);
    }

    for i: 0..7 for 0..N - 1 pool[i].lanes[it] = list[(i * 5 + it) % list.count];

    a0, a1, a2, a3 := list[1], list[2], list[3], list[4];

    for round: 0..1999 {
        into := next(8);
        x := pool[next(8)];
        y := pool[next(8)];
        operation := next(#ifx Float then 6 else 10);

        if operation == {
            case 0; pool[into] = x + y;
            case 1; pool[into] = x - y;
            case 2; pool[into] = x * y;
            case 3; pool[into] = SIMD.min(x, y);
            case 4; pool[into] = SIMD.max(x, y);
            case 5; pool[into] = add_scalar(x, ifx round & 1 then a0 else a1);
            case;
                #if !Float {
                    if operation == {
                        case 6; pool[into] = x & y;
                        case 7; pool[into] = x | y;
                        case 8; pool[into] = x ^ y;
                        case; pool[into] = ~x;
                    }
                }
        }

        a0, a1, a2, a3 = a1, a2, a3, pool[into].lanes[next(N)];
    }

    hash = 0;

    for *pool add_result(it, false);

    print("% x% chain %\n", T, N, formatInt(hash, base = 16));
}

main :: () {
    check(Vector(u8, 16));
    check(Vector(s8, 16));
    check(Vector(u16, 8));
    check(Vector(s16, 8));
    check(Vector(u32, 4));
    check(Vector(s32, 4));
    check(Vector(u64, 2));
    check(Vector(s64, 2));
    check(Vector(float32, 4));
    check(Vector(float64, 2));

    check(Vector(u8, 32));
    check(Vector(s16, 16));
    check(Vector(u32, 8));
    check(Vector(s64, 4));
    check(Vector(float32, 8));
    check(Vector(float64, 4));

    check(Vector(u8, 64));
    check(Vector(s32, 16));
    check(Vector(float32, 16));

    check(Vector(u8, 8));
    check(Vector(u16, 4));
    check(Vector(s32, 2));
    check(Vector(float32, 2));

    check(Vector(u8, 4));
    check(Vector(s16, 2));

    chain(Vector(u8, 32));
    chain(Vector(s16, 8));
    chain(Vector(u32, 4));
    chain(Vector(s64, 4));
    chain(Vector(float32, 8));
    chain(Vector(float64, 2));

    check_bytes(Vector(u8, 16));
    check_bytes(Vector(u8, 32));
    check_bytes(Vector(u8, 64));

    unaligned();
}
