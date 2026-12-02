// Value noise: a random value at every lattice point, blended smoothly between them. It is the
// cheapest smooth noise and looks blockier than gradient noise because its extremes sit on the
// lattice.

// ---- Sampling ----

// Smooth noise in [-1, 1) at `x`. At a whole number it equals the random value of that cell,
// `signed_float(hash(cell, seed))`; between two whole numbers it eases from one value to the next.
//
// ```jai
// n := make_noise(3);
// assert(value_noise(*n, 4.0) == signed_float(hash(4, 3)));
// y := value_noise(*n, 4.5);
// assert(y >= -1 && y < 1);
// ```
value_noise :: (n: *Noise, x: float32) -> float32 {
    return value_blend(n, .[x, 0, 0, 0], .[0, 0, 0, 0], 1);
}

// Smooth noise in [-1, 1) at a 2D, 3D or 4D point. At a lattice point it equals the random value of
// that cell, `signed_float(hash(cell, seed))`. It is smooth, but its features follow the lattice
// axes more visibly than [gradient_noise] and it has no zero crossing at the lattice.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(3);
// corner := IVec2.{ 2, -5 };
// assert(value_noise(*n, Vec2.{ 2, -5 }) == signed_float(hash(corner, 3)));
// assert(value_noise(*n, Vec2.{ 2.3, -4.6 }) < 1);
// ```
value_noise :: (n: *Noise, p: $V/Vec) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    #if V.N == 2 return value_blend(n, .[p.x, p.y, 0, 0], .[0, 0, 0, 0], 2);
    else #if V.N == 3 return value_blend(n, .[p.x, p.y, p.z, 0], .[0, 0, 0, 0], 3);
    else return value_blend(n, .[p.x, p.y, p.z, p.w], .[0, 0, 0, 0], 4);
}

// Value noise that repeats: the value at `x` equals the value at `x + period`, where `period` is a
// whole number of cells (at least 1).
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(3);
// assert(approx_equal(value_noise_tiled(*n, 0.3, 5), value_noise_tiled(*n, 5.3, 5), 1.0e-6));
// ```
value_noise_tiled :: (n: *Noise, x: float32, period: s32) -> float32 {
    return value_blend(n, .[x, 0, 0, 0], .[period, 0, 0, 0], 1);
}

// Value noise that repeats along every axis; each period is a whole number of cells, at least 1.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(3);
// a := value_noise_tiled(*n, Vec2.{ 0.3, 0.8 }, IVec2.{ 5, 4 });
// b := value_noise_tiled(*n, Vec2.{ 5.3, 4.8 }, IVec2.{ 5, 4 });
// assert(approx_equal(a, b, 1.0e-6));
// ```
value_noise_tiled :: (n: *Noise, p: $V/Vec, period: Vec(V.N, s32)) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    #if V.N == 2 return value_blend(n, .[p.x, p.y, 0, 0], .[period.x, period.y, 0, 0], 2);
    else #if V.N == 3 return value_blend(n, .[p.x, p.y, p.z, 0], .[period.x, period.y, period.z, 0], 3);
    else return value_blend(n, .[p.x, p.y, p.z, p.w], .[period.x, period.y, period.z, period.w], 4);
}

#scope_module

// Multilinear blend, with the quintic curve, of the random values at the 2^lanes corners around
// `at`. A period of 0 on an axis means no wrapping.
value_blend :: (n: *Noise, at: [4] float32, period: [4] s32, lanes: s64) -> float32 {
    cell: [4] s32;
    fraction: [4] float32;

    for 0..lanes - 1 {
        cell[it], fraction[it] = split_cell(at[it]);
        fraction[it] = fade(fraction[it]);
    }

    total: float32 = 0;

    for corner: 0..(1 << lanes) - 1 {
        weight: float32 = 1;
        h := n.seed;

        for axis: 0..lanes - 1 {
            step := cast(s32) ((corner >> axis) & 1);
            weight *= ifx step == 1 then fraction[axis] else 1 - fraction[axis];
            h = hash(cast,no_check(u32) wrap_cell(cell[axis] + step, period[axis]), h);
        }

        total += weight * signed_float(h);
    }

    return total;
}
