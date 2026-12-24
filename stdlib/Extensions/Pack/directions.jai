// Unit vectors and rotations in few bits: octahedral encoding for directions (normals, tangents)
// and the "smallest three" encoding for quaternions.

// ---- Octahedral unit vectors ----

// Maps a direction to a point of the square from (-1, -1) to (1, 1) by folding the sphere onto an
// octahedron and flattening it: the upper hemisphere (z >= 0) fills the diamond `|x| + |y| <= 1`
// and the lower hemisphere folds out into the corners. `v` need not have length 1, only a
// direction. A zero or non-finite vector maps to the point for +Z, (0, 0).
//
// ```jai
// #import "Extensions/Linear";
// assert(octahedral_encode(Vec3.Z) == Vec2.{ 0, 0 });
// assert(octahedral_encode(Vec3.X) == Vec2.{ 1, 0 });
// assert(octahedral_encode(Vec3.NEG_Z) == Vec2.{ 1, 1 }); // the corners
// ```
octahedral_encode :: (v: Vec3) -> Vec2 {
    sum := Math.abs(v.x) + Math.abs(v.y) + Math.abs(v.z);
    if sum <= 0 || sum != sum || sum > 3.0e38 return .{ 0, 0 };

    p := Vec2.{ v.x / sum, v.y / sum };

    if v.z < 0 {
        p = .{ (1 - Math.abs(p.y)) * sign_not_zero(p.x), (1 - Math.abs(p.x)) * sign_not_zero(p.y) };
    }

    return p;
}

// The unit direction for a point of the octahedral square. Points outside the square are clamped
// onto it first. It inverts [octahedral_encode]: the result is the normalized input direction.
//
// ```jai
// #import "Extensions/Linear";
// assert(octahedral_decode(Vec2.{ 0, 0 }) == Vec3.Z);
// d := octahedral_decode(octahedral_encode(Vec3.{ 1, 2, -2 }));
// assert(approx_equal(d, Vec3.{ 1, 2, -2 } / 3, 1.0e-6));
// ```
octahedral_decode :: (p: Vec2) -> Vec3 {
    d := decode_direction(p.x, p.y);
    return .{ cast(float32) d.x, cast(float32) d.y, cast(float32) d.z };
}

// A direction in 16 bits: [octahedral_encode] with each coordinate as an 8-bit signed normalized
// integer, `x` in the low byte. The worst angle between a direction and the one it decodes to is
// below 0.7 degrees; typical error is a third of that.
//
// ```jai
// #import "Extensions/Linear";
// n := Vec3.{ 0.3, -0.5, 0.8 };
// d := unpack_octahedral16(pack_octahedral16(n));
// assert(dot(normalize(n), d) > 0.9999);
// ```
pack_octahedral16 :: (v: Vec3) -> u16 {
    return cast,trunc(u16) pack_octahedral(v, 8);
}

// The direction a [pack_octahedral16] value stands for, with length 1.
//
// ```jai
// #import "Extensions/Linear";
// assert(unpack_octahedral16(pack_octahedral16(Vec3.Z)) == Vec3.Z);
// ```
unpack_octahedral16 :: (packed: u16) -> Vec3 {
    return unpack_octahedral(packed, 8);
}

// A direction in 24 bits, in the low bits of a `u32`: each coordinate a 12-bit signed normalized
// integer. The worst angular error is below 0.05 degrees.
//
// ```jai
// #import "Extensions/Linear";
// n := Vec3.{ -0.2, 0.9, 0.1 };
// assert(dot(normalize(n), unpack_octahedral24(pack_octahedral24(n))) > 0.9999999);
// ```
pack_octahedral24 :: (v: Vec3) -> u32 {
    return cast,trunc(u32) pack_octahedral(v, 12);
}

// The direction a [pack_octahedral24] value stands for, with length 1. Bits above the low 24 are
// ignored.
//
// ```jai
// #import "Extensions/Linear";
// assert(unpack_octahedral24(pack_octahedral24(Vec3.NEG_Y)) == Vec3.NEG_Y);
// ```
unpack_octahedral24 :: (packed: u32) -> Vec3 {
    return unpack_octahedral(packed, 12);
}

// A direction in 32 bits: each coordinate a 16-bit signed normalized integer. The worst angular
// error is below 0.003 degrees, finer than `float32` normals need for lighting.
//
// ```jai
// #import "Extensions/Linear";
// n := Vec3.{ 0.6, 0.0, -0.8 };
// assert(dot(n, unpack_octahedral32(pack_octahedral32(n))) > 0.999999);
// ```
pack_octahedral32 :: (v: Vec3) -> u32 {
    return cast,trunc(u32) pack_octahedral(v, 16);
}

// The direction a [pack_octahedral32] value stands for, with length 1.
//
// ```jai
// #import "Extensions/Linear";
// assert(unpack_octahedral32(pack_octahedral32(Vec3.X)) == Vec3.X);
// ```
unpack_octahedral32 :: (packed: u32) -> Vec3 {
    return unpack_octahedral(packed, 16);
}

// ---- Quaternions: smallest three ----

// A unit quaternion in 32 bits. A unit quaternion has four components with sum of squares 1, so the
// largest one can be rebuilt from the other three. The encoding stores which component is largest
// (2 bits, the top two) and the other three as 10-bit integers over -1/sqrt(2) to 1/sqrt(2), the most
// the three can reach. `q` and `-q` are the same rotation, so the largest component is made
// positive first. The rotation error is under 0.3 degrees. `q` need not be normalized exactly; it
// is normalized first, and a zero quaternion packs as the identity.
//
// ```jai
// #import "Extensions/Linear";
// q := from_axis_angle(Quat, normalize(Vec3.{ 1, 2, 3 }), 1.1);
// r := unpack_quat32(pack_quat32(q));
// assert(angle_between(q, r) < 0.005); // radians
// ```
pack_quat32 :: (q: Quat) -> u32 {
    return cast,trunc(u32) pack_smallest_three(q, 10);
}

// The rotation a [pack_quat32] value stands for, as a unit quaternion.
//
// ```jai
// #import "Extensions/Linear";
// assert(approx_equal(unpack_quat32(pack_quat32(Quat.IDENTITY)), Quat.IDENTITY, 2.0e-3)); // the zero parts land on the nearest of 1023 levels
// ```
unpack_quat32 :: (packed: u32) -> Quat {
    return unpack_smallest_three(packed, 10);
}

// A unit quaternion in 64 bits: the same layout as [pack_quat32] with 20-bit components in the low
// 60 bits and the index of the largest in bits 60 and 61. The rotation error is under 0.0003
// degrees.
//
// ```jai
// #import "Extensions/Linear";
// q := from_axis_angle(Quat, Vec3.Y, -2.5);
// assert(angle_between(q, unpack_quat64(pack_quat64(q))) < 1.0e-5);
// ```
pack_quat64 :: (q: Quat) -> u64 {
    return pack_smallest_three(q, 20);
}

// The rotation a [pack_quat64] value stands for, as a unit quaternion.
//
// ```jai
// #import "Extensions/Linear";
// q := Quat.{ 0, 0, 1, 0 };
// assert(approx_equal(unpack_quat64(pack_quat64(q)), q, 1.0e-6));
// ```
unpack_quat64 :: (packed: u64) -> Quat {
    return unpack_smallest_three(packed, 20);
}

#scope_module

sign_not_zero :: inline (x: float32) -> float32 {
    return ifx x >= 0 then 1.0 else -1.0;
}

Direction :: struct {
    x: float64;
    y: float64;
    z: float64;
}

// [octahedral_decode] in float64, so [pack_octahedral] can tell apart candidates that differ by less than
// float32 can resolve.
decode_direction :: (px: float64, py: float64) -> Direction {
    x := clamp(px, -1.0, 1.0);
    y := clamp(py, -1.0, 1.0);
    z := 1 - Math.abs(x) - Math.abs(y);

    if z < 0 {
        folded_x := (1 - Math.abs(y)) * (ifx x >= 0 then 1.0 else -1.0);
        folded_y := (1 - Math.abs(x)) * (ifx y >= 0 then 1.0 else -1.0);
        x = folded_x;
        y = folded_y;
    }

    length := Math.sqrt(x * x + y * y + z * z);

    return .{ x / length, y / length, z / length };
}

// The signed integer coordinates of the octahedral point nearest `v`, `bits` each, packed with the
// first in the low bits. The nearest of the four integer points around the exact position is the
// one whose decoded direction is closest to `v`, which beats plain rounding.
pack_octahedral :: (v: Vec3, bits: u32) -> u32 {
    unit := v;
    // In float64, where the square of no float32 overflows or vanishes.
    x: float64 = v.x;
    y: float64 = v.y;
    z: float64 = v.z;
    length := Math.sqrt(x * x + y * y + z * z);

    // `length - length` is not zero for an infinity or a NaN.
    if length <= 0 || length - length != 0 {
        unit = .{ 0, 0, 1 };
    } else {
        unit = .{ cast(float32) (x / length), cast(float32) (y / length), cast(float32) (z / length) };
    }

    p := octahedral_encode(unit);

    one: s32 = 1;
    limit := (one << (bits - 1)) - 1;
    scale := cast(float32) limit;
    base_x := cast(s32) Math.floor(p.x * scale);
    base_y := cast(s32) Math.floor(p.y * scale);

    best_x := clamp_to(base_x, limit);
    best_y := clamp_to(base_y, limit);
    best_dot: float64 = -2;

    for dy: 0..1 {
        for dx: 0..1 {
            cx := clamp_to(base_x + cast(s32) dx, limit);
            cy := clamp_to(base_y + cast(s32) dy, limit);
            d := decode_direction(cast(float64) cx / cast(float64) limit, cast(float64) cy / cast(float64) limit);
            score := d.x * cast(float64) unit.x + d.y * cast(float64) unit.y + d.z * cast(float64) unit.z;

            if score > best_dot {
                best_dot = score;
                best_x = cx;
                best_y = cy;
            }
        }
    }

    one_bit: u32 = 1;
    mask: u32 = (one_bit << bits) - 1;
    ux := cast,no_check(u32) best_x;
    uy := cast,no_check(u32) best_y;

    return (ux & mask) | ((uy & mask) << bits);
}

unpack_octahedral :: (packed: u32, bits: u32) -> Vec3 {
    one: s32 = 1;
    limit := (one << (bits - 1)) - 1;
    one_bit: u32 = 1;
    mask: u32 = (one_bit << bits) - 1;

    x := sign_extend(packed & mask, bits);
    y := sign_extend((packed >> bits) & mask, bits);
    scale := cast(float32) limit;

    return octahedral_decode(.{ max(cast(float32) x / scale, -1), max(cast(float32) y / scale, -1) });
}

clamp_to :: inline (v: s32, limit: s32) -> s32 {
    return max(-limit, min(limit, v));
}

sign_extend :: inline (field: u32, bits: u32) -> s32 {
    value := cast(s32) field;
    one: s32 = 1;
    if value >= (one << (bits - 1)) value -= one << bits;
    return value;
}

SQRT_HALF :: 0.7071067811865476;

// The three components of `q` other than the largest, quantized to `bits` bits each, with the index
// of the largest above them.
pack_smallest_three :: (q: Quat, bits: u32) -> u64 {
    c := float64.[q.x, q.y, q.z, q.w];
    length := Math.sqrt(c[0] * c[0] + c[1] * c[1] + c[2] * c[2] + c[3] * c[3]);

    if length <= 0 || length != length {
        c = .[0, 0, 0, 1];
    } else {
        for 0..3 c[it] /= length;
    }

    largest := 0;

    for 1..3 {
        if Math.abs(c[it]) > Math.abs(c[largest]) largest = it;
    }

    // q and -q are one rotation: make the largest component positive.
    flip: float64 = ifx c[largest] < 0 then -1.0 else 1.0;

    one: u64 = 1;
    top := cast(float64) ((one << bits) - 1);
    result: u64 = cast(u64) largest << (3 * bits);
    slot: u32 = 0;

    for 0..3 {
        if it == largest continue;

        unit := (c[it] * flip / SQRT_HALF + 1) * 0.5;
        value := cast(u64) Math.floor(clamp(unit, 0.0, 1.0) * top + 0.5);

        result |= value << (slot * bits);
        slot += 1;
    }

    return result;
}

unpack_smallest_three :: (packed: u64, bits: u32) -> Quat {
    one: u64 = 1;
    mask := (one << bits) - 1;
    top := cast(float64) mask;
    largest := cast(s64) ((packed >> (3 * bits)) & 3);

    c: [4] float64;
    sum: float64 = 0;
    slot: u32 = 0;

    for 0..3 {
        if it == largest continue;

        value := cast(float64) ((packed >> (slot * bits)) & mask);

        c[it] = (value / top * 2 - 1) * SQRT_HALF;
        sum += c[it] * c[it];
        slot += 1;
    }

    c[largest] = Math.sqrt(max(cast(float64) 0.0, 1 - sum));

    return .{ cast(float32) c[0], cast(float32) c[1], cast(float32) c[2], cast(float32) c[3] };
}
