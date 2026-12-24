// Property tests for Extensions/Pack: error bounds of the lossy encodings, exact round trips, and
// the bit packer's layout.
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Pack";

between :: (rng: *Rng, low: float64, high: float64) -> float32 {
    return cast(float32) (low + (high - low) * rng_unit(rng));
}

any_unit :: (rng: *Rng) -> float32 {
    return between(rng, 0, 1);
}

any_signed :: (rng: *Rng) -> float32 {
    return between(rng, -1, 1);
}

any_direction :: (rng: *Rng) -> Vec3 {
    // Rejection-sample the unit ball, then normalize: uniform on the sphere.
    while true {
        v := Vec3.{ between(rng, -1, 1), between(rng, -1, 1), between(rng, -1, 1) };
        length := sqrt(v.x * v.x + v.y * v.y + v.z * v.z);
        if length > 0.1 && length <= 1 return .{ v.x / length, v.y / length, v.z / length };
    }

    return .{ 0, 0, 1 };
}

any_rotation :: (rng: *Rng) -> Quat {
    while true {
        q := Quat.{ between(rng, -1, 1), between(rng, -1, 1), between(rng, -1, 1), between(rng, -1, 1) };
        length := sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w);
        if length > 0.1 && length <= 1 return .{ q.x / length, q.y / length, q.z / length, q.w / length };
    }

    return .{ 0, 0, 0, 1 };
}

// The angle in radians between two directions, from the cross and dot products so it stays accurate
// for small angles.
angle_of :: (a: Vec3, b: Vec3) -> float64 {
    cx := cast(float64) a.y * b.z - cast(float64) a.z * b.y;
    cy := cast(float64) a.z * b.x - cast(float64) a.x * b.z;
    cz := cast(float64) a.x * b.y - cast(float64) a.y * b.x;
    d := cast(float64) a.x * b.x + cast(float64) a.y * b.y + cast(float64) a.z * b.z;

    return atan2(sqrt(cx * cx + cy * cy + cz * cz), d);
}

// The angle in radians of the rotation that takes `a` to `b`.
rotation_error :: (a: Quat, b: Quat) -> float64 {
    // The relative rotation a * conjugate(b), whose angle is 2 * atan2(|xyz|, |w|): accurate for small angles.
    ax := cast(float64) a.x;
    ay := cast(float64) a.y;
    az := cast(float64) a.z;
    aw := cast(float64) a.w;
    bx := -cast(float64) b.x;
    by := -cast(float64) b.y;
    bz := -cast(float64) b.z;
    bw := cast(float64) b.w;

    w := aw * bw - ax * bx - ay * by - az * bz;
    x := aw * bx + ax * bw + ay * bz - az * by;
    y := aw * by - ax * bz + ay * bw + az * bx;
    z := aw * bz + ax * by - ay * bx + az * bw;

    return 2 * atan2(sqrt(x * x + y * y + z * z), abs(w));
}

// ---- Normalized integers ----

unorm_errors_are_half_a_step :: (x: float32) {
    expect(abs(unpack_unorm8(pack_unorm8(x)) - x) <= 0.5 / 255 + 1.0e-7, tprint("unorm8 of %", x));
    expect(abs(unpack_unorm16(pack_unorm16(x)) - x) <= 0.5 / 65535 + 1.0e-7, tprint("unorm16 of %", x));
} @test @property(1000) @generate(any_unit)

snorm_errors_are_half_a_step :: (x: float32) {
    expect(abs(unpack_snorm8(pack_snorm8(x)) - x) <= 0.5 / 127 + 1.0e-7, tprint("snorm8 of %", x));
    expect(abs(unpack_snorm16(pack_snorm16(x)) - x) <= 0.5 / 32767 + 1.0e-7, tprint("snorm16 of %", x));
} @test @property(1000) @generate(any_signed)

every_integer_survives_a_round_trip :: () {
    for i: 0..255 expect(pack_unorm8(unpack_unorm8(cast(u8) i)) == cast(u8) i, tprint("unorm8 %", i));
    for i: -127..127 expect(pack_snorm8(unpack_snorm8(cast(s8) i)) == cast(s8) i, tprint("snorm8 %", i));
    for i: 0..65535 expect(pack_unorm16(unpack_unorm16(cast(u16) i)) == cast(u16) i, tprint("unorm16 %", i));
    for i: -32767..32767 expect(pack_snorm16(unpack_snorm16(cast(s16) i)) == cast(s16) i, tprint("snorm16 %", i));
} @test

out_of_range_values_clamp_and_nan_is_zero :: () {
    nan := cast,force(float32) 0x7fc00000;
    inf := cast,force(float32) 0x7f800000;

    expect(pack_unorm8(-3) == 0 && pack_unorm8(7) == 255 && pack_unorm8(nan) == 0, "unorm8");
    expect(pack_snorm8(-3) == -127 && pack_snorm8(7) == 127 && pack_snorm8(nan) == 0, "snorm8");
    expect(pack_unorm16(-inf) == 0 && pack_unorm16(inf) == 65535 && pack_unorm16(nan) == 0, "unorm16");
    expect(pack_snorm16(-inf) == -32767 && pack_snorm16(inf) == 32767 && pack_snorm16(nan) == 0, "snorm16");
    expect(pack_rgb10a2(.{ nan, 2, -1, 9 }) == 0xc00ffc00, "rgb10a2 clamps");
} @test

rgb10a2_round_trips_within_half_a_step :: (x: float32) {
    c := unpack_rgb10a2(pack_rgb10a2(.{ x, 1 - x, x * x, x }));

    expect(abs(c.x - x) <= 0.5 / 1023 + 1.0e-7 && abs(c.y - (1 - x)) <= 0.5 / 1023 + 1.0e-7, tprint("rgb of %", x));
    expect(abs(c.w - x) <= 0.5 / 3 + 1.0e-7, tprint("alpha of %", x));
} @test @property(500) @generate(any_unit)

// ---- Half floats ----

half_error_is_relative_to_the_value :: (x: float32) {
    value := x * 1000;
    back := to_float(to_half(value));

    // 11 significant bits: the relative error is at most 2^-11.
    expect(abs(back - value) <= abs(value) * 0.00048828125 + 1.0e-12, tprint("half of %: %", value, back));
} @test @property(1000) @generate(any_signed)

// ---- R11G11B10F and RGB9E5 ----

r11g11b10f_error_is_relative_to_the_value :: (x: float32) {
    value := x * 4000;
    v := unpack_r11g11b10f(pack_r11g11b10f(.{ value, value, value }));

    // 7 significant bits in red and green, 6 in blue.
    expect(abs(v.x - value) <= value * 0.0078125 && abs(v.y - value) <= value * 0.0078125, tprint("red/green of %: %", value, v));
    expect(abs(v.z - value) <= value * 0.015625, tprint("blue of %: %", value, v));
} @test @property(500) @generate(any_unit)

rgb9e5_error_is_relative_to_the_largest_channel :: (x: float32) {
    big := 0.001 + x * 1000;
    v := unpack_rgb9e5(pack_rgb9e5(.{ big, big * x, big * 0.01 }));

    // 9 mantissa bits relative to the shared exponent: at most 1/512 of the largest channel.
    tolerance := big / 512 + 1.0e-9;

    expect(abs(v.x - big) <= tolerance && abs(v.y - big * x) <= tolerance && abs(v.z - big * 0.01) <= tolerance, tprint("% gave %", big, v));
} @test @property(500) @generate(any_unit)

// ---- Octahedral directions ----

octahedral_encode_and_decode_invert_each_other :: (v: Vec3) {
    d := octahedral_decode(octahedral_encode(v));
    expect(angle_of(v, d) < 1.0e-6, tprint("% came back as %", v, d));
    expect(abs(length(d) - 1) < 1.0e-6, "unit length");
} @test @property(1000) @generate(any_direction)

octahedral_angular_error_is_bounded :: (v: Vec3) {
    // The documented bounds; the worst of 200,000 directions was 0.63, 0.040 and 0.0025 degrees.
    e16 := angle_of(v, unpack_octahedral16(pack_octahedral16(v))) * 180 / PI;
    e24 := angle_of(v, unpack_octahedral24(pack_octahedral24(v))) * 180 / PI;
    e32 := angle_of(v, unpack_octahedral32(pack_octahedral32(v))) * 180 / PI;

    expect(e16 < 0.7, tprint("16 bits: % degrees for %", e16, v));
    expect(e24 < 0.05, tprint("24 bits: % degrees for %", e24, v));
    expect(e32 < 0.003, tprint("32 bits: % degrees for %", e32, v));
} @test @property(2000) @generate(any_direction)

octahedral_axes_are_exact :: () {
    for axis: Vec3.[.{ 1, 0, 0 }, .{ -1, 0, 0 }, .{ 0, 1, 0 }, .{ 0, -1, 0 }, .{ 0, 0, 1 }, .{ 0, 0, -1 }] {
        expect(unpack_octahedral16(pack_octahedral16(axis)) == axis, tprint("16 bits %", axis));
        expect(unpack_octahedral24(pack_octahedral24(axis)) == axis, tprint("24 bits %", axis));
        expect(unpack_octahedral32(pack_octahedral32(axis)) == axis, tprint("32 bits %", axis));
    }
} @test

octahedral_zero_and_non_unit_input :: () {
    expect(unpack_octahedral32(pack_octahedral32(.{ 0, 0, 0 })) == Vec3.{ 0, 0, 1 }, "zero packs as +Z");
    d := unpack_octahedral32(pack_octahedral32(.{ 0, 0, -50 }));
    expect(d == Vec3.{ 0, 0, -1 }, tprint("a long vector: %", d));
} @test

octahedral_words_use_only_their_bits :: (v: Vec3) {
    expect(pack_octahedral24(v) < 0x1000000, "24 bits");
    expect(unpack_octahedral24(pack_octahedral24(v) | 0xff000000) == unpack_octahedral24(pack_octahedral24(v)), "high byte ignored");
} @test @property(200) @generate(any_direction)

// ---- Quaternions ----

quaternion_error_is_bounded :: (q: Quat) {
    e32 := rotation_error(q, unpack_quat32(pack_quat32(q))) * 180 / PI;
    e64 := rotation_error(q, unpack_quat64(pack_quat64(q))) * 180 / PI;

    expect(e32 < 0.3, tprint("32 bits: % degrees for %", e32, q));
    expect(e64 < 0.0003, tprint("64 bits: % degrees for %", e64, q));
} @test @property(2000) @generate(any_rotation)

quaternion_unpacks_to_unit_length :: (q: Quat) {
    r := unpack_quat32(pack_quat32(q));
    expect(abs(r.x * r.x + r.y * r.y + r.z * r.z + r.w * r.w - 1) < 1.0e-5, tprint("% gave %", q, r));
} @test @property(500) @generate(any_rotation)

negated_quaternions_pack_alike :: (q: Quat) {
    n := Quat.{ -q.x, -q.y, -q.z, -q.w };
    expect(pack_quat32(q) == pack_quat32(n), "q and -q are one rotation");
    expect(pack_quat64(q) == pack_quat64(n), "q and -q are one rotation, 64 bits");
} @test @property(300) @generate(any_rotation)

quaternion_largest_index_is_stored_on_top :: () {
    expect(pack_quat32(.{ 1, 0, 0, 0 }) >> 30 == 0, "x");
    expect(pack_quat32(.{ 0, 1, 0, 0 }) >> 30 == 1, "y");
    expect(pack_quat32(.{ 0, 0, 1, 0 }) >> 30 == 2, "z");
    expect(pack_quat32(.{ 0, 0, 0, 1 }) >> 30 == 3, "w");
    expect(pack_quat64(.{ 0, 0, 1, 0 }) >> 60 == 2, "z, 64 bits");
    expect(pack_quat32(.{ 0, 0, 0, 0 }) >> 30 == 3, "a zero quaternion is the identity");
} @test

// ---- Bit packer ----

Field :: struct {
    value: u64;
    bits: s64;
}

Fields :: struct {
    count: s64;
    items: [40] Field;
}

any_fields :: (rng: *Rng) -> Fields {
    fields: Fields;
    fields.count = cast(s64) (rng_u64(rng) % 40) + 1;

    for 0..fields.count - 1 {
        bits := cast(s64) (rng_u64(rng) % 64) + 1;
        raw := rng_u64(rng);
        one: u64 = 1;

        fields.items[it].bits = bits;
        fields.items[it].value = ifx bits == 64 then raw else raw & ((one << cast(u64) bits) - 1);
    }

    return fields;
}

written_fields_read_back_the_same :: (fields: Fields) {
    w: Bit_Writer;

    defer free_bit_writer(*w);

    total := 0;

    for 0..fields.count - 1 {
        write_bits(*w, fields.items[it].value, fields.items[it].bits);
        total += fields.items[it].bits;
    }

    expect(w.bit_count == total && w.bytes.count == (total + 7) / 8, tprint("% bits in % bytes", w.bit_count, w.bytes.count));

    r := Bit_Reader.{ bytes = bit_writer_bytes(*w) };

    for 0..fields.count - 1 {
        field := fields.items[it];
        got := read_bits(*r, field.bits);
        expect(got == field.value, tprint("field % of % bits: wrote %, read %", it, field.bits, field.value, got));
    }

    expect(!r.overrun, "no overrun");
} @test @property(300) @generate(any_fields)

the_first_value_sits_in_the_low_bits :: () {
    w: Bit_Writer;

    defer free_bit_writer(*w);

    write_bits(*w, 5, 3);
    write_bits(*w, 17, 5);
    write_bits(*w, 0x1ff, 9);

    expect(w.bytes.count == 3 && w.bytes[0] == 141 && w.bytes[1] == 0xff && w.bytes[2] == 0x01, tprint("% % %", w.bytes[0], w.bytes[1], w.bytes[2]));
} @test

extra_high_bits_of_a_value_are_ignored :: () {
    w: Bit_Writer;

    defer free_bit_writer(*w);

    write_bits(*w, 0xffff, 4);
    write_bits(*w, 0, 4);
    expect(w.bytes[0] == 0x0f, tprint("%", w.bytes[0]));
} @test

reading_past_the_end_sets_overrun :: () {
    data := u8.[0xff];
    r := Bit_Reader.{ bytes = data };

    expect(read_bits(*r, 8) == 0xff && !r.overrun, "the whole byte");
    expect(read_bits(*r, 3) == 0 && r.overrun, "past the end");
} @test

quantized_values_are_within_half_a_level :: (x: float32) {
    for bits: s64.[4, 8, 11, 16, 24] {
        low: float32 = -7.5;
        high: float32 = 120;
        value := low + (high - low) * x;

        w: Bit_Writer;

        write_quantized(*w, value, low, high, bits);
        r := Bit_Reader.{ bytes = bit_writer_bytes(*w) };
        back := read_quantized(*r, low, high, bits);

        one: u64 = 1;
        level := cast(float64) (high - low) / cast(float64) ((one << cast(u64) bits) - 1);

        expect(abs(cast(float64) back - cast(float64) value) <= level / 2 * 1.000001 + 1.0e-5, tprint("% bits, value %: %", bits, value, back));
        free_bit_writer(*w);
    }
} @test @property(300) @generate(any_unit)

quantize_clamps_and_the_ends_are_exact :: () {
    nan := cast,force(float32) 0x7fc00000;

    expect(quantize(-5, 0, 1, 10) == 0 && quantize(5, 0, 1, 10) == 1023 && quantize(nan, 0, 1, 10) == 0, "clamping");
    expect(dequantize(0, -3, 9, 10) == -3 && dequantize(1023, -3, 9, 10) == 9, "ends");
    expect(quantize(1, 0, 1, 32) == 0xffffffff, "32 bits");
} @test

// The squares of these components leave float32's range; the direction is still plain.
octahedral_directions_of_any_length :: () {
    for axis: Vec3.[Vec3.X, Vec3.Y, Vec3.NEG_X, Vec3.NEG_Y] {
        for scale: float32.[cast(float32) 1.0e20, cast(float32) 3.0e38, cast(float32) 1.0e-25, cast(float32) 1.0e-44] {
            v := axis * scale;

            expect(unpack_octahedral16(pack_octahedral16(v)) == axis, tprint("16 bits %", v));
            expect(unpack_octahedral32(pack_octahedral32(v)) == axis, tprint("32 bits %", v));
        }
    }
} @test
