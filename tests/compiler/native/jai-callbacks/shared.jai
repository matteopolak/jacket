// Ours: procedure values crossing between jaic-built programs, libraries and the interpreter
// Procedures with Jai-convention signatures that both the program and the library implement, and
// `check`, which calls a table of them. Each side runs `check` over the other's table.
#import "Basic";

#add_context callbacks_tag: s64;

Vector :: struct {
    x, y, z: float32;
}

Wide :: struct {
    a, b, c: s64;
}

Ops :: struct {
    integers: (a: s8, b: s16, c: s32, d: s64) -> s64;
    floats: (a: float32, b: float64, c: float32) -> float64;
    bytes: (a: bool, b: u8) -> bool, u8;
    // Past the registers, with narrow values on the stack.
    stacked: (a: s64, b: s64, c: s64, d: s64, e: s64, f: s64, g: s64, h: s64, i: s32, j: s8, k: s16, l: s32) -> s64;
    stacked_floats: (a: float64, b: float64, c: float64, d: float64, e: float64, f: float64, g: float64, h: float64, i: float32, j: float32) -> float64;
    vector: (v: Vector, k: float32) -> Vector;
    wide: (w: Wide) -> Wide;
    text: (s: string) -> string;
    // Several results: in registers everywhere, then past them on some CPUs.
    pair: (a: s32) -> s32, s32;
    mixed: (a: s32) -> s8, float64, s32, float32, s16;
    three_floats: (a: float64) -> float64, float32, float64;
    four_floats: (a: float32) -> float32, float32, float32, float32;
    four_integers: (a: s64) -> s64, s64, s64, s64;
    spilled: (a: s32) -> s8, float64, s32, float32, s16, u8, s64;
    nine: (a: s64) -> s64, s64, s64, s64, s64, s64, s64, s64, s64;
    // The context the caller passes, and its allocator.
    context_tag: () -> s64;
    allocate: (count: s64) -> [] u8;
}

fill :: (ops: *Ops) {
    ops.integers = integers;
    ops.floats = floats;
    ops.bytes = bytes;
    ops.stacked = stacked;
    ops.stacked_floats = stacked_floats;
    ops.vector = vector;
    ops.wide = wide;
    ops.text = text;
    ops.pair = pair;
    ops.mixed = mixed;
    ops.three_floats = three_floats;
    ops.four_floats = four_floats;
    ops.four_integers = four_integers;
    ops.spilled = spilled;
    ops.nine = nine;
    ops.context_tag = context_tag;
    ops.allocate = allocate;
}

integers :: (a: s8, b: s16, c: s32, d: s64) -> s64 {
    return a + b * 10 + c * 100 + d * 1000;
}

floats :: (a: float32, b: float64, c: float32) -> float64 {
    return a + b * 10 + c * 100;
}

bytes :: (a: bool, b: u8) -> bool, u8 {
    return !a, b + 1;
}

stacked :: (a: s64, b: s64, c: s64, d: s64, e: s64, f: s64, g: s64, h: s64, i: s32, j: s8, k: s16, l: s32) -> s64 {
    return a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7 + h * 8 + i * 9 + j * 10 + k * 11 + l * 12;
}

stacked_floats :: (a: float64, b: float64, c: float64, d: float64, e: float64, f: float64, g: float64, h: float64, i: float32, j: float32) -> float64 {
    return a + b * 2 + c * 3 + d * 4 + e * 5 + f * 6 + g * 7 + h * 8 + i * 9 + j * 10;
}

vector :: (v: Vector, k: float32) -> Vector {
    return .{ v.x * k, v.y * k, v.z * k };
}

wide :: (w: Wide) -> Wide {
    return .{ w.c, w.a, w.b };
}

text :: (s: string) -> string {
    return .{ s.count - 2, s.data + 1 };
}

pair :: (a: s32) -> s32, s32 {
    return a / 2, a % 2;
}

mixed :: (a: s32) -> s8, float64, s32, float32, s16 {
    return cast(s8) (a - 100), a + 0.5, -a, xx (a + 0.25), cast(s16) (a * 2);
}

three_floats :: (a: float64) -> float64, float32, float64 {
    return a + 1, cast(float32) (a + 2), a + 3;
}

four_floats :: (a: float32) -> float32, float32, float32, float32 {
    return a + 1, a + 2, a + 3, a + 4;
}

four_integers :: (a: s64) -> s64, s64, s64, s64 {
    return a, a + 1, a + 2, a + 3;
}

spilled :: (a: s32) -> s8, float64, s32, float32, s16, u8, s64 {
    return cast(s8) -a, a + 0.5, a * 3, xx (a + 0.25), cast(s16) -a, cast(u8) a, a * 1000000000;
}

nine :: (a: s64) -> s64, s64, s64, s64, s64, s64, s64, s64, s64 {
    return a, a * 2, a * 3, a * 4, a * 5, a * 6, a * 7, a * 8, a * 9;
}

context_tag :: () -> s64 {
    return context.callbacks_tag;
}

allocate :: (count: s64) -> [] u8 {
    bytes := NewArray(count, u8);
    for *bytes it.* = cast(u8) (it_index + 1);
    return bytes;
}

// What calling every procedure of `ops` returns, one line each.
check :: (ops: *Ops) -> string {
    b: String_Builder;

    print_to_builder(*b, "integers %\n", ops.integers(-1, -2, -3, -4));
    print_to_builder(*b, "floats %\n", ops.floats(0.5, 0.25, -2));
    flipped, next := ops.bytes(true, 254);

    print_to_builder(*b, "bytes % %\n", flipped, next);
    print_to_builder(*b, "stacked %\n", ops.stacked(1, 2, 3, 4, 5, 6, 7, 8, -9, -10, -11, 12));
    print_to_builder(*b, "stacked floats %\n", ops.stacked_floats(1, 2, 3, 4, 5, 6, 7, 8, 9, 10));
    v := ops.vector(.{ 1, 2, 3 }, 2);

    print_to_builder(*b, "vector % % %\n", v.x, v.y, v.z);
    w := ops.wide(.{ 1, 2, 3 });

    print_to_builder(*b, "wide % % %\n", w.a, w.b, w.c);
    print_to_builder(*b, "text %\n", ops.text("[inner]"));
    half, rest := ops.pair(-7);

    print_to_builder(*b, "pair % %\n", half, rest);
    m0, m1, m2, m3, m4 := ops.mixed(7);

    print_to_builder(*b, "mixed % % % % %\n", m0, m1, m2, m3, m4);
    t0, t1, t2 := ops.three_floats(10);

    print_to_builder(*b, "three floats % % %\n", t0, t1, t2);
    f0, f1, f2, f3 := ops.four_floats(20);

    print_to_builder(*b, "four floats % % % %\n", f0, f1, f2, f3);
    i0, i1, i2, i3 := ops.four_integers(30);

    print_to_builder(*b, "four integers % % % %\n", i0, i1, i2, i3);
    s0, s1, s2, s3, s4, s5, s6 := ops.spilled(5);

    print_to_builder(*b, "spilled % % % % % % %\n", s0, s1, s2, s3, s4, s5, s6);
    n0, n1, n2, n3, n4, n5, n6, n7, n8 := ops.nine(3);

    print_to_builder(*b, "nine % % % % % % % % %\n", n0, n1, n2, n3, n4, n5, n6, n7, n8);

    tagged := context;
    tagged.callbacks_tag = 41;
    push_context tagged {
        print_to_builder(*b, "context tag %\n", ops.context_tag());
    }

    bytes := ops.allocate(4);

    print_to_builder(*b, "allocated %\n", bytes);
    free(bytes.data);

    return builder_to_string(*b);
}
