// 32-byte vectors passed and returned between procedures declared for AVX2 and procedures that
// are not, both ways, by value and through procedure pointers, and an AVX2 procedure that C
// calls. `crates/jaic-cli/tests/native/vector_ops.rs` compares each backend with the interpreter.
//
// Ours: jaic's own calling convention around `#target_features`.
#import "Basic";
#import "Extensions/SIMD";

libc :: #system_library "libc";
qsort :: (base: *void, count: u64, size: u64, compare: (a: *void, b: *void) -> s32 #c_call) #foreign libc;

Operation :: #type (a: u8x32, b: u8x32, x: float, c: u32x8) -> u8x32, u32x8, float;

wide :: (a: u8x32, b: u8x32, x: float, c: u32x8) -> u8x32, u32x8, float #target_features "avx2" {
    return a + b, c + c, x * 2;
}

narrow :: (a: u8x32, b: u8x32, x: float, c: u32x8) -> u8x32, u32x8, float {
    return a - b, c * c, x + 1;
}

show :: (name: string, a: u8x32, c: u32x8, x: float) {
    print("% % % %\n", name, a.lanes, c.lanes, x);
}

// Each calls the other kind, directly and through a pointer, with its own vectors live across
// the call.
from_wide :: (a: u8x32, b: u8x32, c: u32x8, f: Operation) #target_features "avx2" {
    kept := a ^ b;
    r, s, x := narrow(a, b, 1.5, c);

    show("wide-narrow", r + kept, s, x);
    r, s, x = f(a, b, 2.5, c);
    show("wide-pointer", r + kept, s, x);
}

from_narrow :: (a: u8x32, b: u8x32, c: u32x8, f: Operation) {
    kept := a ^ b;
    r, s, x := wide(a, b, 3.5, c);

    show("narrow-wide", r + kept, s, x);
    r, s, x = f(a, b, 4.5, c);
    show("narrow-pointer", r + kept, s, x);
}

calls := 0;

compare :: (a: *void, b: *void) -> s32 #c_call {
    push_context {
        return compare_wide((cast(*u32x8) a).*, (cast(*u32x8) b).*);
    }
}

compare_wide :: (a: u32x8, b: u32x8) -> s32 #target_features "avx2" {
    calls += 1;

    different := to_bits(ne(a, b));
    if !different return 0;

    less := to_bits(lt(a, b));
    lowest := different & (~different + 1);

    return ifx less & lowest then cast(s32) -1 else 1;
}

main :: () {
    a, b: u8x32 = ---;
    c: u32x8 = ---;

    for 0..31 {
        a.lanes[it] = cast,trunc(u8) (it * 37 + 5);
        b.lanes[it] = cast,trunc(u8) (it * 101 + 250);
    }

    for 0..7 c.lanes[it] = cast(u32) (it * 100_000 + 3);

    from_wide(a, b, c, narrow);
    from_wide(a, b, c, wide);
    from_narrow(a, b, c, wide);
    from_narrow(a, b, c, narrow);

    list: [12] u32x8;

    for *element, i: list for 0..7 element.lanes[it] = cast(u32) ((i * 7 + 3) % 12 * 10 + it);

    qsort(list.data, cast(u64) list.count, size_of(u32x8), compare);

    for list print("% ", it.lanes[0]);

    print("\nsorted with calls: %\n", calls > 0);
}
