// Gradient noise: Ken Perlin's improved noise. Every lattice point gets a pseudo-random direction
// from a 256-entry permutation table, each corner of the cell around the sample contributes its
// direction dotted with the offset to the sample, and a quintic curve blends the corners. The 3D
// form follows the method of his paper "Improving Noise" (SIGGRAPH 2002). Seed 0 uses the permutation
// listed in his reference implementation, so it gives the classic values. The 1D, 2D and 4D forms use the same table, curve and hashing.

// ---- Sampling ----

// Smooth noise in [-1, 1] at `x`, with value 0 at every whole number. Most values lie within about
// 0.5 of 0. A different seed in `n` gives a different curve.
//
// ```jai
// n := make_noise(1);
// assert(gradient_noise(*n, 3.0) == 0); // whole numbers are always 0
// y := gradient_noise(*n, 3.4);
// assert(y >= -1 && y <= 1 && y == gradient_noise(*n, 3.4));
// ```
gradient_noise :: (n: *Noise, x: float32) -> float32 {
    return perlin1(n, x, 0);
}

// Smooth noise at a 2D, 3D or 4D point: the same value for the same point and seed, the value 0 at
// every whole-number point, and smooth in between. 2D values are in [-1, 1]; 3D and 4D values are
// too, but for rare points that reach about 1.04 in magnitude, so clamp them where the range must
// hold. Features are about one unit wide, so scale the coordinates to choose their size: `p * 0.05`
// makes features 20 units wide.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(1);
// assert(gradient_noise(*n, Vec2.{ 2, 5 }) == 0); // lattice points are always 0
// h := gradient_noise(*n, Vec3.{ 0.3, 1.7, 2.2 });
// assert(h >= -1.04 && h <= 1.04);
// ```
gradient_noise :: (n: *Noise, p: $V/Vec) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    #if V.N == 2 return perlin2(n, p.x, p.y, 0, 0);
    else #if V.N == 3 return perlin3(n, p.x, p.y, p.z, 0, 0, 0);
    else return perlin4(n, p.x, p.y, p.z, p.w, 0, 0, 0, 0);
}

// Gradient noise that repeats: the value at `x` equals the value at `x + period`. `period` is a
// whole number of lattice cells (at least 1). Use it for textures that wrap around.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(5);
// a := gradient_noise_tiled(*n, 0.7, 4);
// b := gradient_noise_tiled(*n, 4.7, 4);
// assert(approx_equal(a, b, 1.0e-6));
// ```
gradient_noise_tiled :: (n: *Noise, x: float32, period: s32) -> float32 {
    return perlin1(n, x, period);
}

// Gradient noise that repeats along every axis: moving by `period.x` along x, `period.y` along y
// (and so on) returns the same value. Each period is a whole number of lattice cells, at least 1.
// A 256 by 256 texture that tiles with 8 cells across is `period = .{ 8, 8 }` and
// `p = pixel * (8.0 / 256)`.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(5);
// a := gradient_noise_tiled(*n, Vec2.{ 0.7, 1.3 }, IVec2.{ 4, 3 });
// b := gradient_noise_tiled(*n, Vec2.{ 4.7, 4.3 }, IVec2.{ 4, 3 });
// assert(approx_equal(a, b, 1.0e-6));
// ```
gradient_noise_tiled :: (n: *Noise, p: $V/Vec, period: Vec(V.N, s32)) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    #if V.N == 2 return perlin2(n, p.x, p.y, period.x, period.y);
    else #if V.N == 3 return perlin3(n, p.x, p.y, p.z, period.x, period.y, period.z);
    else return perlin4(n, p.x, p.y, p.z, p.w, period.x, period.y, period.z, period.w);
}

#scope_module

// Ken Perlin's permutation of 0 to 255.
PERMUTATION :: u8.[
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225,
    140, 36, 103, 30, 69, 142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148,
    247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219, 203, 117, 35, 11, 32,
    57, 177, 33, 88, 237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175,
    74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83, 111, 229, 122,
    60, 211, 133, 230, 220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54,
    65, 25, 63, 161, 1, 216, 80, 73, 209, 76, 132, 187, 208, 89, 18, 169,
    200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173, 186, 3, 64,
    52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212,
    207, 206, 59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170, 213,
    119, 248, 152, 2, 44, 154, 163, 70, 221, 153, 101, 155, 167, 43, 172, 9,
    129, 22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232, 178, 185, 112, 104,
    218, 246, 97, 228, 251, 34, 242, 193, 238, 210, 144, 12, 191, 179, 162, 241,
    81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157,
    184, 84, 204, 176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93,
    222, 114, 67, 29, 24, 72, 243, 141, 128, 195, 78, 66, 215, 61, 156, 180,
];

// The quintic blend 6t^5 - 15t^4 + 10t^3: zero slope at both ends.
fade :: inline (t: float32) -> float32 {
    return t * t * t * (t * (t * 6 - 15) + 10);
}

blend :: inline (t: float32, a: float32, b: float32) -> float32 {
    return a + t * (b - a);
}

// The lattice cell of `x` and the position inside it, from 0 up to 1.
split_cell :: (x: float32) -> s32, float32 {
    clamped := x;

    if clamped != clamped clamped = 0;
    if clamped > 1.0e9 clamped = 1.0e9;
    if clamped < -1.0e9 clamped = -1.0e9;

    floored := Math.floor(clamped);

    return cast,no_check(s32) floored, clamped - floored;
}

// `cell` brought into 0 to `period - 1`; unchanged when `period` is 0 (no tiling).
wrap_cell :: inline (cell: s32, period: s32) -> s32 {
    if period <= 0 return cell;

    r := cell % period;
    if r < 0 r += period;
    return r;
}

// One step of the hash chain: the table entry for the previous entry plus this coordinate.
lattice_step :: inline (previous: u32, coordinate: s32, scramble: u32) -> u32 {
    return cast(u32) PERMUTATION[(previous + ((cast,no_check(u32) coordinate) ^ scramble)) & 255];
}

// The gradient of the reference's `grad`: a dot product with one of 12 directions, picked by the
// low four bits of `h`.
gradient_dot3 :: inline (hash: u32, twist: u32, x: float32, y: float32, z: float32) -> float32 {
    h := (hash ^ twist) & 15;
    u := ifx h < 8 then x else y;
    v := ifx h < 4 then y else ifx h == 12 || h == 14 then x else z;
    return (ifx (h & 1) == 0 then u else -u) + (ifx (h & 2) == 0 then v else -v);
}

// 32 directions: three of the four axes with every sign, the fourth left out.
gradient_dot4 :: inline (hash: u32, twist: u32, x: float32, y: float32, z: float32, w: float32) -> float32 {
    g := (hash ^ twist) & 31;
    a := x;
    b := y;
    c := z;

    skipped := g >> 3;

    if skipped == 0 {
        a = y;
        b = z;
        c = w;
    } else if skipped == 1 {
        b = z;
        c = w;
    } else if skipped == 2 {
        c = w;
    }

    return (ifx (g & 1) == 0 then a else -a) + (ifx (g & 2) == 0 then b else -b) + (ifx (g & 4) == 0 then c else -c);
}

// The result is 2/3 of the sum, which maps the value 1.5 that a cell's center can reach to 1. Points
// near the center can pass it, up to about 1.025 after scaling.
FOURTH_SCALE :: 2.0 / 3.0;

perlin1 :: (n: *Noise, x: float32, period: s32) -> float32 {
    cell, fx := split_cell(x);
    x0 := wrap_cell(cell, period);
    x1 := wrap_cell(cell + 1, period);

    h0 := lattice_step(lattice_step(lattice_step(0, x0, n.axis[0]), 0, n.axis[1]), 0, n.axis[2]);
    h1 := lattice_step(lattice_step(lattice_step(0, x1, n.axis[0]), 0, n.axis[1]), 0, n.axis[2]);

    g0 := ifx ((h0 ^ n.twist) & 1) == 0 then fx else -fx;
    g1 := ifx ((h1 ^ n.twist) & 1) == 0 then fx - 1 else 1 - fx;

    // The slopes are +-1, so the result would only span [-0.5, 0.5].
    return 2 * blend(fade(fx), g0, g1);
}

// The 2D form is the 3D one on the plane z = 0, as in the reference.
perlin2 :: (n: *Noise, x: float32, y: float32, period_x: s32, period_y: s32) -> float32 {
    cx, fx := split_cell(x);
    cy, fy := split_cell(y);

    x0 := wrap_cell(cx, period_x);
    x1 := wrap_cell(cx + 1, period_x);
    y0 := wrap_cell(cy, period_y);
    y1 := wrap_cell(cy + 1, period_y);

    u := fade(fx);
    v := fade(fy);

    a0 := lattice_step(0, x0, n.axis[0]);
    a1 := lattice_step(0, x1, n.axis[0]);

    h00 := lattice_step(lattice_step(a0, y0, n.axis[1]), 0, n.axis[2]);
    h10 := lattice_step(lattice_step(a1, y0, n.axis[1]), 0, n.axis[2]);
    h01 := lattice_step(lattice_step(a0, y1, n.axis[1]), 0, n.axis[2]);
    h11 := lattice_step(lattice_step(a1, y1, n.axis[1]), 0, n.axis[2]);

    return blend(
        v,
        blend(u, gradient_dot3(h00, n.twist, fx, fy, 0), gradient_dot3(h10, n.twist, fx - 1, fy, 0)),
        blend(u, gradient_dot3(h01, n.twist, fx, fy - 1, 0), gradient_dot3(h11, n.twist, fx - 1, fy - 1, 0))
    );
}

perlin3 :: (n: *Noise, x: float32, y: float32, z: float32, period_x: s32, period_y: s32, period_z: s32) -> float32 {
    cx, fx := split_cell(x);
    cy, fy := split_cell(y);
    cz, fz := split_cell(z);

    x0 := wrap_cell(cx, period_x);
    x1 := wrap_cell(cx + 1, period_x);
    y0 := wrap_cell(cy, period_y);
    y1 := wrap_cell(cy + 1, period_y);
    z0 := wrap_cell(cz, period_z);
    z1 := wrap_cell(cz + 1, period_z);

    u := fade(fx);
    v := fade(fy);
    w := fade(fz);

    a0 := lattice_step(0, x0, n.axis[0]);
    a1 := lattice_step(0, x1, n.axis[0]);

    b00 := lattice_step(a0, y0, n.axis[1]);
    b01 := lattice_step(a0, y1, n.axis[1]);
    b10 := lattice_step(a1, y0, n.axis[1]);
    b11 := lattice_step(a1, y1, n.axis[1]);

    h000 := lattice_step(b00, z0, n.axis[2]);
    h001 := lattice_step(b00, z1, n.axis[2]);
    h010 := lattice_step(b01, z0, n.axis[2]);
    h011 := lattice_step(b01, z1, n.axis[2]);
    h100 := lattice_step(b10, z0, n.axis[2]);
    h101 := lattice_step(b10, z1, n.axis[2]);
    h110 := lattice_step(b11, z0, n.axis[2]);
    h111 := lattice_step(b11, z1, n.axis[2]);

    t := n.twist;

    return blend(
        w,
        blend(
            v,
            blend(u, gradient_dot3(h000, t, fx, fy, fz), gradient_dot3(h100, t, fx - 1, fy, fz)),
            blend(u, gradient_dot3(h010, t, fx, fy - 1, fz), gradient_dot3(h110, t, fx - 1, fy - 1, fz))
        ),
        blend(
            v,
            blend(u, gradient_dot3(h001, t, fx, fy, fz - 1), gradient_dot3(h101, t, fx - 1, fy, fz - 1)),
            blend(u, gradient_dot3(h011, t, fx, fy - 1, fz - 1), gradient_dot3(h111, t, fx - 1, fy - 1, fz - 1))
        )
    );
}

perlin4 :: (n: *Noise, x: float32, y: float32, z: float32, w: float32, period_x: s32, period_y: s32, period_z: s32, period_w: s32) -> float32 {
    cx, fx := split_cell(x);
    cy, fy := split_cell(y);
    cz, fz := split_cell(z);
    cw, fw := split_cell(w);

    xs := s32.[wrap_cell(cx, period_x), wrap_cell(cx + 1, period_x)];
    ys := s32.[wrap_cell(cy, period_y), wrap_cell(cy + 1, period_y)];
    zs := s32.[wrap_cell(cz, period_z), wrap_cell(cz + 1, period_z)];
    ws := s32.[wrap_cell(cw, period_w), wrap_cell(cw + 1, period_w)];

    u := fade(fx);
    v := fade(fy);
    s := fade(fz);
    r := fade(fw);

    // slab[k] is the 3D blend over x, y and z at the lattice layer `ws[k]`.
    slab: [2] float32;

    for k: 0..1 {
        corners: [8] float32;

        for corner: 0..7 {
            i := corner & 1;
            j := (corner >> 1) & 1;
            l := (corner >> 2) & 1;

            h := lattice_step(lattice_step(lattice_step(lattice_step(0, xs[i], n.axis[0]), ys[j], n.axis[1]), zs[l], n.axis[2]), ws[k], n.axis[3]);

            corners[corner] = gradient_dot4(h, n.twist, fx - cast(float32) i, fy - cast(float32) j, fz - cast(float32) l, fw - cast(float32) k);
        }

        slab[k] = blend(
            s,
            blend(v, blend(u, corners[0], corners[1]), blend(u, corners[2], corners[3])),
            blend(v, blend(u, corners[4], corners[5]), blend(u, corners[6], corners[7]))
        );
    }

    return FOURTH_SCALE * blend(r, slab[0], slab[1]);
}
