// Integer hashing and random directions: cheap, stateless and the same on every platform.

// ---- Hashing ----

// A well-mixed 32-bit number for `value` under `seed`. Equal inputs always give equal outputs, a
// different `seed` gives an unrelated sequence, and for one seed every `value` gives a different
// result. It is meant for procedural generation (what is in this cell, which tile is here), not for
// security.
//
// ```jai
// assert(hash(7) == hash(7));
// assert(hash(7) != hash(8) && hash(7, 1) != hash(7, 2));
// ```
hash :: (value: u32, seed: u32 = 0) -> u32 {
    return finalize(value ^ finalize(seed ^ 0x9e3779b9));
}

// The hash of a grid cell: an `IVec2`, `IVec3`, `IVec4` or the unsigned `UVec` forms. Every
// element takes part, and `(1, 2)` and `(2, 1)` give different results.
//
// ```jai
// #import "Extensions/Linear";
// cell := IVec2.{ 3, -4 };
// assert(hash(cell, 9) == hash(cell, 9));
// assert(hash(cell, 9) != hash(IVec2.{ -4, 3 }, 9));
// ```
hash :: (cell: $V/Vec, seed: u32 = 0) -> u32 #modify {
    return elements_are_integers(V);
} {
    h := seed;

    for 0..V.N - 1 {
        h = hash(cast,no_check(u32) cell.e[it], h);
    }

    return h;
}

// Turns a hash into a number from 0 up to, but not including, 1. Every result is a multiple of
// 2^-24, so it is exact in `float32`.
//
// ```jai
// u := unit_float(hash(42));
// assert(u >= 0 && u < 1);
// assert(unit_float(0) == 0 && unit_float(0xffffffff) < 1);
// ```
unit_float :: (h: u32) -> float32 {
    return cast(float32) (h >> 8) * (1.0 / 16777216.0);
}

// Turns a hash into a number from -1 up to, but not including, 1; a multiple of 2^-23.
//
// ```jai
// s := signed_float(hash(42));
// assert(s >= -1 && s < 1);
// assert(signed_float(0) == -1 && signed_float(0x80000000) == 0);
// ```
signed_float :: (h: u32) -> float32 {
    return cast(float32) (h >> 8) * (1.0 / 8388608.0) - 1;
}

// ---- Random directions ----

// A direction picked by `value`, uniformly spread over the circle (`Vec2`) or the sphere (`Vec3`), with
// length 1. Pass `hash(cell, seed)` to get one stable direction per cell. The same `value` gives
// the same direction.
//
// ```jai
// #import "Extensions/Linear";
// h := hash(IVec3.{ 1, 2, 3 }, 7);
// v := random_unit_vector(Vec3, h);
// assert(approx_equal(length(v), 1, 1.0e-6));
// assert(random_unit_vector(Vec3, h) == v);
// ```
random_unit_vector :: ($V: Type, value: u32) -> V #modify {
    return vector_is_2d_or_3d(V);
} {
    h := finalize(value + 0x3c6ef372);

    #if V.N == 2 {
        angle := unit_float(h) * (2 * Math.PI);
        return .{ Math.cos(angle), Math.sin(angle) };
    } else {
        z := signed_float(h);
        ring := Math.sqrt(max(0.0, 1 - z * z));
        angle := unit_float(finalize(h + 0x6a09e667)) * (2 * Math.PI);
        return .{ ring * Math.cos(angle), ring * Math.sin(angle), z };
    }
}

// A point picked by `value`, uniformly spread inside the disc (`Vec2`) or ball (`Vec3`) of radius 1.
//
// ```jai
// #import "Extensions/Linear";
// p := random_in_unit_ball(Vec3, hash(5));
// assert(length(p) <= 1);
// ```
random_in_unit_ball :: ($V: Type, value: u32) -> V #modify {
    return vector_is_2d_or_3d(V);
} {
    direction := random_unit_vector(V, value);
    u := unit_float(finalize(value ^ 0xbb67ae85));

    #if V.N == 2 {
        return direction * Math.sqrt(u);
    } else {
        return direction * Math.pow(u, 1.0 / 3.0);
    }
}

// ---- Support ----

#scope_module

// The Murmur3 finalizer: a one-to-one mixing of 32 bits. It maps 0 to 0.
finalize :: (h: u32) -> u32 {
    x := h;
    x ^= x >> 16;
    x *= 0x85ebca6b;
    x ^= x >> 13;
    x *= 0xc2b2ae35;
    x ^= x >> 16;

    return x;
}

elements_are_integers :: (V: Type) -> bool, string {
    info := cast(*Type_Info_Struct) V;

    for info.members {
        if it.name == "x" {
            return (cast(*Type_Info) it.type).type == .INTEGER, "Noise: hash takes a vector of integers (IVec or UVec); convert a Vec with floor first";
        }
    }

    return false, "Noise: hash takes a vector of integers (IVec or UVec)";
}

vector_is_2d_or_3d :: (V: Type) -> bool, string {
    info := cast(*Type_Info_Struct) V;
    has_z := false;
    has_w := false;
    has_x := false;

    for info.members {
        if it.name == "x" has_x = true;
        if it.name == "z" has_z = true;
        if it.name == "w" has_w = true;
    }

    if !has_x || has_w return false, "Noise: this needs a Vec2 or a Vec3";

    return true, "";
}
