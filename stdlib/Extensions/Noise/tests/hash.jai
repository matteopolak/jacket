// The integer hash and the random direction helpers.
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Noise";

hash_spreads_sequential_inputs_evenly :: () {
    // 64000 consecutive inputs into 16 buckets by the top four bits: about 4000 each.
    buckets: [16] s64;

    for i: 0..63999 {
        buckets[hash(cast(u32) i, 3) >> 28] += 1;
    }

    for count: buckets expect(count > 3700 && count < 4300, tprint("bucket % holds %", it_index, count));
} @test

hash_changes_about_half_the_bits_for_a_one_bit_change :: () {
    // The avalanche property: flipping one input bit flips each output bit with probability 1/2.
    flips: s64;

    for i: 0..999 {
        a := hash(cast(u32) i * 2654435761, 11);

        for bit: 0..31 {
            b := hash((cast(u32) i * 2654435761) ^ (cast(u32) 1 << cast(u32) bit), 11);
            flips += popcount_of(a ^ b);
        }
    }

    ratio := cast(float64) flips / (1000 * 32 * 32);

    expect(ratio > 0.49 && ratio < 0.51, tprint("%\% of the output bits flipped", ratio * 100));
} @test

popcount_of :: (v: u32) -> s64 {
    count: s64;
    x := v;

    while x != 0 {
        count += cast(s64) (x & 1);
        x >>= 1;
    }

    return count;
}

hash_depends_on_seed_value_and_element_order :: () {
    expect(hash(1) != hash(2) && hash(1, 0) != hash(1, 1), "value and seed");
    expect(hash(IVec2.{ 1, 2 }) != hash(IVec2.{ 2, 1 }), "order of elements");
    expect(hash(IVec3.{ 1, 2, 3 }) != hash(IVec3.{ 1, 3, 2 }), "order of 3 elements");
    expect(hash(UVec2.{ 5, 6 }, 9) == hash(IVec2.{ 5, 6 }, 9), "signed and unsigned agree");
    expect(hash(IVec2.{ -1, 0 }) != hash(IVec2.{ 0, -1 }), "negative cells");
} @test

unit_and_signed_floats_cover_their_ranges :: () {
    expect(unit_float(0) == 0 && unit_float(0xffffffff) < 1 && unit_float(0xffffffff) > 0.9999999, "unit_float ends");
    expect(signed_float(0) == -1 && signed_float(0xffffffff) < 1 && signed_float(0xffffffff) > 0.9999998, "signed_float ends");

    low: float32 = 1;
    high: float32 = 0;

    for i: 0..9999 {
        u := unit_float(hash(cast(u32) i));
        low = min(low, u);
        high = max(high, u);
    }

    expect(low < 0.01 && high > 0.99, tprint("unit_float spans % to %", low, high));
} @test

random_unit_vectors_have_length_one_and_are_spread_evenly :: () {
    sum2 := Vec2.ZERO;
    sum3 := Vec3.ZERO;
    z_squared: float32 = 0;
    count := 20000;

    for i: 0..count - 1 {
        h := hash(cast(u32) i, 5);
        a := random_unit_vector(Vec2, h);
        b := random_unit_vector(Vec3, h);

        expect(approx_equal(length(a), 1, 1.0e-6) && approx_equal(length(b), 1, 1.0e-6), tprint("lengths % %", length(a), length(b)));
        sum2 += a;
        sum3 += b;
        z_squared += b.z * b.z;
    }

    // The mean direction is 0 and, on the sphere, the mean of z squared is 1/3.
    expect(length(sum2) / cast(float32) count < 0.03 && length(sum3) / cast(float32) count < 0.03, tprint("means % %", length(sum2) / cast(float32) count, length(sum3) / cast(float32) count));
    expect(abs(z_squared / cast(float32) count - 1.0 / 3.0) < 0.02, tprint("mean z squared %", z_squared / cast(float32) count));
} @test

random_points_in_the_unit_ball_stay_inside_and_fill_it :: () {
    inside_half_2 := 0;
    inside_half_3 := 0;
    count := 20000;

    for i: 0..count - 1 {
        h := hash(cast(u32) i, 6);
        a := random_in_unit_ball(Vec2, h);
        b := random_in_unit_ball(Vec3, h);

        expect(length(a) <= 1 && length(b) <= 1, tprint("lengths % %", length(a), length(b)));
        if length(a) < 0.5 inside_half_2 += 1;
        if length(b) < 0.5 inside_half_3 += 1;
    }

    // A uniform disc has a quarter of its points within half the radius; a ball, an eighth.
    expect(abs(cast(float32) inside_half_2 / cast(float32) count - 0.25) < 0.02, tprint("disc: %", inside_half_2));
    expect(abs(cast(float32) inside_half_3 / cast(float32) count - 0.125) < 0.02, tprint("ball: %", inside_half_3));
} @test
