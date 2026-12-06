// Simplex-style noise after OpenSimplex2F by KdotJPG (CC0, https://github.com/KdotJPG/OpenSimplex2):
// standard simplex noise in 2D, a body-centered cubic lattice in 3D and five shifted copies of the
// A4 lattice in 4D. Unlike gradient noise it has no visible axis-aligned grain. With seed `s` the
// values match the reference implementation's `noise2`, `noise3_Classic` and `noise4_Classic` for
// seed `s`, to float32 precision.

// ---- Sampling ----

// How the lattices of [simplex_noise] are turned relative to the axes. The classic orientation lines
// the lattice up with the coordinate axes, which leaves a faint diagonal pattern in axis-aligned
// slices. The `IMPROVE_` orientations rotate the lattice so that the named axes (the ones you sample
// across, such as the ground plane) look the same in every direction, and the remaining axis is
// the odd one out: height, depth or time.
//
// - 2D: `CLASSIC` and `IMPROVE_X`, which is better when you step along x in the inner loop.
// - 3D: `CLASSIC`, `IMPROVE_XY` (z is the odd axis; use it for terrain seen from above or an animation
//   over z) and `IMPROVE_XZ` (y is the odd axis; use it when y is up).
// - 4D: `CLASSIC`; `IMPROVE_XYZ` (w is the odd axis; every 3D slice at fixed w looks even, as for an
//   animated 3D volume); `IMPROVE_XYZ_XY` and `IMPROVE_XYZ_XZ`, which also give the 3D slices the
//   orientation of `IMPROVE_XY` and `IMPROVE_XZ`; and `IMPROVE_XY_ZW`, which makes both the xy plane and
//   the zw plane look even.
//
// Every orientation gives the same kind of noise, in the same range, with different values, so
// pick one and keep it. An orientation that does not exist for the dimension is an error.
Simplex_Orientation :: enum u8 {
    CLASSIC;
    IMPROVE_X;
    IMPROVE_XY;
    IMPROVE_XZ;
    IMPROVE_XYZ;
    IMPROVE_XYZ_XY;
    IMPROVE_XYZ_XZ;
    IMPROVE_XY_ZW;
}

// Smooth noise in [-1, 1] at `x`. There is no OpenSimplex2 form in 1D, so this is the simplex
// construction on a line: every whole number has a slope of plus or minus 3.16 picked from the
// seed's table, and the two nearest ones each add `(1 - d^2)^4 * slope * d`, where `d` is the
// signed distance to that whole number. Unlike [gradient_noise] it is not 0 at whole numbers.
// Features are about one unit wide.
//
// ```jai
// n := make_noise(1);
// v := simplex_noise(*n, 10.25);
// assert(v >= -1 && v <= 1 && v == simplex_noise(*n, 10.25));
// ```
simplex_noise :: (n: *Noise, x: float32) -> float32 {
    return simplex1(n, x);
}

// Smooth noise in [-1, 1] at a 2D, 3D or 4D point. It has no grain along the axes, which makes it
// the better choice for terrain seen from above, clouds and anything where a repeating square
// pattern would show. It costs a little more than [gradient_noise] in 2D and 3D, and less in 4D.
// Features are about one unit wide. Unlike gradient noise it is not 0 at whole numbers.
// `orientation` turns the lattice; see [Simplex_Orientation].
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(1);
// v := simplex_noise(*n, Vec2.{ 10.25, 3.5 });
// assert(v >= -1 && v <= 1 && v == simplex_noise(*n, Vec2.{ 10.25, 3.5 }));
// assert(simplex_noise(*n, Vec3.{ 1, 2, 3 }) != simplex_noise(*n, Vec3.{ 1, 2, 3.5 }));
// ground := simplex_noise(*n, Vec3.{ 4.5, 7.25, 0.5 }, .IMPROVE_XY); // z is height or time
// assert(ground >= -1 && ground <= 1);
// ```
simplex_noise :: (n: *Noise, p: $V/Vec, orientation := Simplex_Orientation.CLASSIC) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    #if V.N == 2 return simplex2(n, p.x, p.y, orientation);
    else #if V.N == 3 return simplex3(n, p.x, p.y, p.z, orientation);
    else return simplex4(n, p.x, p.y, p.z, p.w, orientation);
}

// Simplex noise that repeats: the value at `x` equals the value at `x + period`. The period is in
// the same units as `x` (not whole cells) and must be positive. The line is wound onto a circle of
// circumference `period` and sampled as 2D noise, so it costs about as much as 2D [simplex_noise].
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(2);
// assert(approx_equal(simplex_noise_tiled(*n, 1.5, 8), simplex_noise_tiled(*n, 9.5, 8), 1.0e-4));
// ```
simplex_noise_tiled :: (n: *Noise, x: float32, period: float32) -> float32 {
    c := circle_point(x, period);
    return simplex2(n, c[0], c[1], .CLASSIC);
}

// Simplex noise that repeats along every axis: the value at `p` equals the value at `p + .{ period.x, 0 }`,
// at `p + .{ 0, period.y }` and so on. The periods are in the same units as `p` (not whole cells)
// and must be positive. Each axis is wound onto a circle of circumference `period`, which makes
// the point a position on a torus in twice as many dimensions, and the noise is sampled there:
// 4D noise for a 2D tile, so it costs about as much as 4D [simplex_noise]. The tile of 3D and 4D
// samples is a 6D and an 8D noise on the lattice described below, so it costs several times
// more. Features are the same size as in the untiled form.
//
// The 3D and 4D tiles are not OpenSimplex2: that has no form above 4D. They use the plain simplex
// construction: the points of the skewed lattice around the sample are the corners of one simplex,
// each has a random direction of plus or minus one in every element from the seed, and each adds
// `(1/2 - d^2)^4 * (direction . d)` where `d` is the offset to it. The sum is scaled so that it cannot
// leave [-1, 1]. In many dimensions a sample is far from most corners, so the values are small:
// typically about 0.1 in 3D and 0.05 in 4D (untiled simplex noise is about 0.4 and 0.25), and the peaks
// reach about 0.8 and 0.6. Multiply by 3 or 5 and clamp, or use the result as one octave among
// several, when you need more contrast.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(2);
// a := simplex_noise_tiled(*n, Vec2.{ 1.5, 2.25 }, Vec2.{ 8, 6 });
// b := simplex_noise_tiled(*n, Vec2.{ 9.5, 8.25 }, Vec2.{ 8, 6 });
// assert(approx_equal(a, b, 1.0e-4));
// c := simplex_noise_tiled(*n, Vec3.{ 0.5, 1.5, 2.5 }, Vec3.{ 4, 5, 6 });
// d := simplex_noise_tiled(*n, Vec3.{ 4.5, 1.5, 8.5 }, Vec3.{ 4, 5, 6 });
// assert(approx_equal(c, d, 1.0e-4));
// ```
simplex_noise_tiled :: (n: *Noise, p: $V/Vec, period: V) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    // Each axis becomes a circle with circumference `period`, so a step of 1 along the torus is a
    // step of 1 in space.
    wound: [8] float32;

    for 0..V.N - 1 {
        c := circle_point(p.e[it], period.e[it]);
        wound[it * 2] = c[0];
        wound[it * 2 + 1] = c[1];
    }

    #if V.N == 2 return simplex4(n, wound[0], wound[1], wound[2], wound[3], .CLASSIC);
    else return simplex_nd(n, wound, V.N * 2);
}

#scope_module

// Fills the 2048-entry table the simplex lookups index: a shuffle of 0 to 2047 driven by a 64-bit
// linear congruential generator seeded with the seed.
fill_shuffle :: (n: *Noise) {
    source: [2048] u16;
    for 0..2047 source[it] = cast(u16) it;

    state: u64 = n.seed;
    i: s64 = 2047;

    while i >= 0 {
        state = state * 6364136223846793005 + 1442695040888963407;

        // The remainder keeps the sign of the dividend; a negative one is brought into range.
        signed := cast,no_check(s64) (state + 31);
        r := signed % (i + 1);

        if r < 0 r += i + 1;

        n.shuffle[i] = source[r];
        source[r] = source[i];
        i -= 1;
    }
}

TABLE_MASK :: 2047;

// The gradient for a table value: `which` picks the direction, in the 2D table of 24, the 3D
// table of 48 or the 4D table of 160.
gradient2 :: inline (index: u16) -> float32, float32 {
    k := cast(s64) (index % 24) * 2;
    return cast(float32) GRADIENTS_2D[k], cast(float32) GRADIENTS_2D[k + 1];
}

gradient3 :: inline (index: u16) -> float32, float32, float32 {
    k := cast(s64) (index % 48) * 3;
    return cast(float32) GRADIENTS_3D[k], cast(float32) GRADIENTS_3D[k + 1], cast(float32) GRADIENTS_3D[k + 2];
}

gradient4 :: inline (index: u16) -> float32, float32, float32, float32 {
    k := cast(s64) (index % 160) * 4;
    return cast(float32) GRADIENTS_4D[k], cast(float32) GRADIENTS_4D[k + 1], cast(float32) GRADIENTS_4D[k + 2], cast(float32) GRADIENTS_4D[k + 3];
}

// The lattice cell of `x`, as the reference's `fastFloor`; coordinates are limited to +-1e9.
floor_cell :: inline (x: float32) -> s32 {
    clamped := x;

    if clamped != clamped clamped = 0;
    if clamped > 1.0e9 clamped = 1.0e9;
    if clamped < -1.0e9 clamped = -1.0e9;

    return cast,no_check(s32) Math.floor(clamped);
}

// ---- 2D ----

SKEW2 :: 0.366025403784439;
ROOT2OVER2 :: 0.7071067811865476;
ROOT3OVER3 :: 0.577350269189626;
UNSKEW2 :: -0.211324865405187;

// The three lattice points around a cell, as (x, y) steps; the cell's upper or lower triangle
// picks which three of the four are used.
SIMPLEX2_POINTS :: s32.[1, 0, 0, 0, 1, 1, 0, 1];

simplex2 :: (n: *Noise, x: float32, y: float32, orientation: Simplex_Orientation) -> float32 {
    xs: float32 = ---;
    ys: float32 = ---;

    if orientation == .CLASSIC {
        s := cast(float32) SKEW2 * (x + y);
        xs = x + s;
        ys = y + s;
    } else if orientation == .IMPROVE_X {
        // The skew and a quarter turn in one step, so the x axis runs along a lattice line.
        along := x * cast(float32) ROOT2OVER2;
        across := y * cast(float32) (ROOT2OVER2 * (1 + 2 * SKEW2));

        xs = across + along;
        ys = across - along;
    } else {
        xs = 0;
        ys = 0;
        assert(false, tprint("Noise: 2D simplex noise has no % orientation", orientation));
    }

    xsb := floor_cell(xs);
    ysb := floor_cell(ys);
    xsi := xs - cast(float32) xsb;
    ysi := ys - cast(float32) ysb;

    index := cast(s64) ((ysi - xsi) / 2 + 1);

    ssi := (xsi + ysi) * cast(float32) UNSKEW2;
    xi := xsi + ssi;
    yi := ysi + ssi;

    value: float32 = 0;

    for 0..2 {
        k := (index + it) * 2;
        sx := SIMPLEX2_POINTS[k];
        sy := SIMPLEX2_POINTS[k + 1];

        ssv := cast(float32) (sx + sy) * cast(float32) UNSKEW2;
        dx := xi + (cast(float32) -sx - ssv);
        dy := yi + (cast(float32) -sy - ssv);

        attn := 0.5 - dx * dx - dy * dy;

        if attn <= 0 continue;

        pxm := cast,no_check(u32) ((xsb + sx) & TABLE_MASK);
        pym := cast,no_check(u32) ((ysb + sy) & TABLE_MASK);

        gx, gy := gradient2(n.shuffle[n.shuffle[pxm] ^ pym]);

        attn *= attn;
        value += attn * attn * (gx * dx + gy * dy);
    }

    return value;
}

// ---- 3D ----

// Where each of the 8 candidate points of the body-centered cubic lattice sits in the unit cube
// of the sample's octant: a coordinate is a whole step (0 or 1) or twice the octant bit, and the
// second lattice sits half a step away. Points are visited in order, and a point out of range or in
// range sends the walk to the next point listed for that outcome (-1 ends it).
NEXT_ON_MISS :: s32.[1, 2, 3, 4, 5, 6, 7, -1];
NEXT_ON_HIT :: s32.[1, 2, 6, 5, 5, -1, -1, -1];

simplex3 :: (n: *Noise, x: float32, y: float32, z: float32, orientation: Simplex_Orientation) -> float32 {
    xr: float32 = ---;
    yr: float32 = ---;
    zr: float32 = ---;

    if orientation == .CLASSIC {
        // The orthonormal rotation that makes the two cubic lattices of the reference.
        r := (2.0 / 3.0) * (x + y + z);

        xr = r - x;
        yr = r - y;
        zr = r - z;
    } else if orientation == .IMPROVE_XY {
        // A rotation that sends the lattice's main diagonal to z, so the xy plane cuts it evenly.
        xy := x + y;
        s2 := xy * cast(float32) UNSKEW2;
        zz := z * cast(float32) ROOT3OVER3;

        xr = x + s2 + zz;
        yr = y + s2 + zz;
        zr = xy * cast(float32) -ROOT3OVER3 + zz;
    } else if orientation == .IMPROVE_XZ {
        xz := x + z;
        s2 := xz * cast(float32) UNSKEW2;
        yy := y * cast(float32) ROOT3OVER3;

        xr = x + s2 + yy;
        zr = z + s2 + yy;
        yr = xz * cast(float32) -ROOT3OVER3 + yy;
    } else {
        xr = 0;
        yr = 0;
        zr = 0;
        assert(false, tprint("Noise: 3D simplex noise has no % orientation", orientation));
    }

    xrb := floor_cell(xr);
    yrb := floor_cell(yr);
    zrb := floor_cell(zr);
    xri := xr - cast(float32) xrb;
    yri := yr - cast(float32) yrb;
    zri := zr - cast(float32) zrb;

    // The octant of the cube the sample is in.
    xht := cast(s32) (xri + 0.5);
    yht := cast(s32) (yri + 0.5);
    zht := cast(s32) (zri + 0.5);

    value: float32 = 0;
    point := 0;

    while point >= 0 {
        // Step on the lattice, in cell units, and which of the two cubic lattices it belongs to.
        xv: s32 = ---;
        yv: s32 = ---;
        zv: s32 = ---;
        lattice: s32 = 0;

        if point == 0 {
            xv = xht;
            yv = yht;
            zv = zht;
        } else if point == 1 {
            xv = 1;
            yv = 1;
            zv = 1;
            lattice = 1;
        } else if point == 2 {
            xv = xht ^ 1;
            yv = yht;
            zv = zht;
        } else if point == 3 {
            xv = xht;
            yv = yht ^ 1;
            zv = zht;
        } else if point == 4 {
            xv = xht;
            yv = yht;
            zv = zht ^ 1;
        } else if point == 5 {
            xv = 2 * xht;
            yv = 1;
            zv = 1;
            lattice = 1;
        } else if point == 6 {
            xv = 1;
            yv = 2 * yht;
            zv = 1;
            lattice = 1;
        } else {
            xv = 1;
            yv = 1;
            zv = 2 * zht;
            lattice = 1;
        }

        half := cast(float32) lattice * 0.5;
        dxr := xri + (cast(float32) -xv + half);
        dyr := yri + (cast(float32) -yv + half);
        dzr := zri + (cast(float32) -zv + half);

        attn := 0.5 - dxr * dxr - dyr * dyr - dzr * dzr;

        if attn < 0 {
            point = NEXT_ON_MISS[point];
        } else {
            shift := lattice * 1024;
            pxm := cast,no_check(u32) ((xrb + xv + shift) & TABLE_MASK);
            pym := cast,no_check(u32) ((yrb + yv + shift) & TABLE_MASK);
            pzm := cast,no_check(u32) ((zrb + zv + shift) & TABLE_MASK);

            index := n.shuffle[n.shuffle[pxm] ^ pym] ^ pzm;
            gx, gy, gz := gradient3(n.shuffle[index]);

            attn *= attn;
            value += attn * attn * (gx * dxr + gy * dyr + gz * dzr);
            point = NEXT_ON_HIT[point];
        }
    }

    return value;
}

// ---- 4D ----

SKEW4 :: 0.309016994374947;
UNSKEW4 :: -0.138196601125011;

simplex4 :: (n: *Noise, x: float32, y: float32, z: float32, w: float32, orientation: Simplex_Orientation) -> float32 {
    xs: float32 = ---;
    ys: float32 = ---;
    zs: float32 = ---;
    ws: float32 = ---;

    if orientation == .CLASSIC {
        s := cast(float32) UNSKEW4 * (x + y + z + w);

        xs = x + s;
        ys = y + s;
        zs = z + s;
        ws = w + s;
    } else if orientation == .IMPROVE_XYZ_XY {
        xy := x + y;
        s2 := xy * cast(float32) UNSKEW2;
        zz := z * cast(float32) 0.28867513459481294226;
        ww := w * cast(float32) 0.2236067977499788;

        xs = x + (zz + ww + s2);
        ys = y + (zz + ww + s2);
        zs = xy * cast(float32) -0.57735026918962599998 + (zz + ww);
        ws = z * cast(float32) -0.866025403784439 + ww;
    } else if orientation == .IMPROVE_XYZ_XZ {
        xz := x + z;
        s2 := xz * cast(float32) UNSKEW2;
        yy := y * cast(float32) 0.28867513459481294226;
        ww := w * cast(float32) 0.2236067977499788;

        xs = x + (yy + ww + s2);
        zs = z + (yy + ww + s2);
        ys = xz * cast(float32) -0.57735026918962599998 + (yy + ww);
        ws = y * cast(float32) -0.866025403784439 + ww;
    } else if orientation == .IMPROVE_XYZ {
        xyz := x + y + z;
        ww := w * cast(float32) 0.2236067977499788;
        s2 := xyz * cast(float32) -0.16666666666666666 + ww;

        xs = x + s2;
        ys = y + s2;
        zs = z + s2;
        ws = cast(float32) -0.5 * xyz + ww;
    } else if orientation == .IMPROVE_XY_ZW {
        s2 := (x + y) * cast(float32) -0.178275657951399372 + (z + w) * cast(float32) 0.215623393288842828;
        t2 := (z + w) * cast(float32) -0.403949762580207112 + (x + y) * cast(float32) -0.375199083010075342;

        xs = x + s2;
        ys = y + s2;
        zs = z + t2;
        ws = w + t2;
    } else {
        xs = 0;
        ys = 0;
        zs = 0;
        ws = 0;
        assert(false, tprint("Noise: 4D simplex noise has no % orientation", orientation));
    }

    xsb := floor_cell(xs);
    ysb := floor_cell(ys);
    zsb := floor_cell(zs);
    wsb := floor_cell(ws);
    xsi := xs - cast(float32) xsb;
    ysi := ys - cast(float32) ysb;
    zsi := zs - cast(float32) zsb;
    wsi := ws - cast(float32) wsb;

    // In the lower half, flip so the code for the upper half serves both; flipped back later.
    sum := xsi + ysi + zsi + wsi;
    ssi := sum * cast(float32) SKEW4;
    lower := sum < 2;

    if lower {
        xsi = 1 - xsi;
        ysi = 1 - ysi;
        zsi = 1 - zsi;
        wsi = 1 - wsi;
        sum = 4 - sum;
    }

    // Opposing vertex pairs of the octahedron in the middle of the stretched tesseract.
    aabb := xsi + ysi - zsi - wsi;
    abab := xsi - ysi + zsi - wsi;
    abba := xsi - ysi - zsi + wsi;
    aabb_score := Math.abs(aabb);
    abab_score := Math.abs(abab);
    abba_score := Math.abs(abba);

    vertex: s32 = ---;
    via: s32 = ---;
    vib: s32 = ---;
    asi: float32 = ---;
    bsi: float32 = ---;

    if aabb_score > abab_score && aabb_score > abba_score {
        if aabb > 0 {
            asi = zsi;
            bsi = wsi;
            vertex = 0b0011;
            via = 0b0111;
            vib = 0b1011;
        } else {
            asi = xsi;
            bsi = ysi;
            vertex = 0b1100;
            via = 0b1101;
            vib = 0b1110;
        }
    } else if abab_score > abba_score {
        if abab > 0 {
            asi = ysi;
            bsi = wsi;
            vertex = 0b0101;
            via = 0b0111;
            vib = 0b1101;
        } else {
            asi = xsi;
            bsi = zsi;
            vertex = 0b1010;
            via = 0b1011;
            vib = 0b1110;
        }
    } else {
        if abba > 0 {
            asi = ysi;
            bsi = zsi;
            vertex = 0b1001;
            via = 0b1011;
            vib = 0b1101;
        } else {
            asi = xsi;
            bsi = wsi;
            vertex = 0b0110;
            via = 0b0111;
            vib = 0b1110;
        }
    }

    if bsi > asi {
        via = vib;
        swap := bsi;
        bsi = asi;
        asi = swap;
    }

    if sum + asi > 3 {
        vertex = via;
        if sum + bsi > 4 vertex = 0b1111;
    }

    if lower {
        xsi = 1 - xsi;
        ysi = 1 - ysi;
        zsi = 1 - zsi;
        wsi = 1 - wsi;
        vertex ^= 0b1111;
    }

    value: float32 = 0;

    // Five points, from five copies of the A4 lattice.
    for 0..4 {
        vx := vertex & 1;
        vy := (vertex >> 1) & 1;
        vz := (vertex >> 2) & 1;
        vw := (vertex >> 3) & 1;

        xsb += vx + 409;
        ysb += vy + 409;
        zsb += vz + 409;
        wsb += vw + 409;

        vertex_sum := cast(float32) (vx + vy + vz + vw);
        ssv := vertex_sum * cast(float32) SKEW4;

        dx := xsi + ssi + (cast(float32) -vx - ssv);
        dy := ysi + ssi + (cast(float32) -vy - ssv);
        dz := zsi + ssi + (cast(float32) -vz - ssv);
        dw := wsi + ssi + (cast(float32) -vw - ssv);

        attn := 0.5 - dx * dx - dy * dy - dz * dz - dw * dw;

        if attn > 0 {
            pxm := cast,no_check(u32) (xsb & TABLE_MASK);
            pym := cast,no_check(u32) (ysb & TABLE_MASK);
            pzm := cast,no_check(u32) (zsb & TABLE_MASK);
            pwm := cast,no_check(u32) (wsb & TABLE_MASK);

            index := n.shuffle[n.shuffle[n.shuffle[pxm] ^ pym] ^ pzm] ^ pwm;
            gx, gy, gz, gw := gradient4(n.shuffle[index]);

            attn *= attn;
            value += attn * attn * (gx * dx + gy * dy + gz * dz + gw * dw);
        }

        if it == 4 break;

        // Move to the same vertex on the lattice copy shifted down by <-0.2, -0.2, -0.2, -0.2>.
        xsi += 0.2 - cast(float32) vx;
        ysi += 0.2 - cast(float32) vy;
        zsi += 0.2 - cast(float32) vz;
        wsi += 0.2 - cast(float32) vw;
        ssi += (0.8 - vertex_sum) * cast(float32) SKEW4;

        // The next point is the closest vertex of the 4-simplex whose base is the one just added.
        score0 := 1.0 + ssi * cast(float32) (-1.0 / SKEW4);

        vertex = 0;

        if xsi >= ysi && xsi >= zsi && xsi >= wsi && xsi >= score0 {
            vertex = 0b0001;
        } else if ysi > xsi && ysi >= zsi && ysi >= wsi && ysi >= score0 {
            vertex = 0b0010;
        } else if zsi > xsi && zsi > ysi && zsi >= wsi && zsi >= score0 {
            vertex = 0b0100;
        } else if wsi > xsi && wsi > ysi && wsi > zsi && wsi >= score0 {
            vertex = 0b1000;
        }
    }

    return value;
}

// ---- 1D ----

// The slope at each whole number: 256/81 rounded down, which is the size that makes the sum of two
// neighbours peak at exactly 1 (at the middle between two slopes of opposite sign), and rounding
// down keeps float32 arithmetic from passing it.
SLOPE1: float32 : 3.1604936;

simplex1 :: (n: *Noise, x: float32) -> float32 {
    cell, f := split_cell(x);
    value: float32 = 0;

    for 0..1 {
        d := f - cast(float32) it;
        attn := 1 - d * d;
        slope := ifx (n.shuffle[cast,no_check(u32) (cell + cast(s32) it) & TABLE_MASK] & 1) == 0 then SLOPE1 else -SLOPE1;

        attn *= attn;
        value += attn * attn * slope * d;
    }

    return value;
}

// ---- Tiling ----

// The point on a circle of circumference `period` that `x` winds to; `x` and `x + period` give the
// same point. Reducing `x` first keeps the angle exact far from the origin.
circle_point :: (x: float32, period: float32) -> [2] float32 {
    turns := x / period;
    turns -= Math.floor(turns);

    radius := period / (2 * Math.PI);
    angle := turns * (2 * Math.PI);

    return .[radius * Math.cos(angle), radius * Math.sin(angle)];
}

// ---- 6D and 8D, for tiling ----

// Simplex noise in 6 or 8 dimensions: skew so the lattice of whole numbers becomes a lattice of
// simplices, find the simplex around the point (its corners add one whole step per axis in order of
// the largest fractions first), and sum a radial kernel at each corner.
ND_SKEW :: float64.[0, 0, 0, 0, 0, 0, 0.27429188517743178, 0, 0.25];
ND_UNSKEW :: float64.[0, 0, 0, 0, 0, 0, 0.10367258783179550, 0, 0.083333333333333333];

// 108 is just under the largest value one corner can reach (about 108.74 for unit directions),
// divided by the length of a direction with plus or minus 1 in every element.
ND_SCALE :: float64.[0, 0, 0, 0, 0, 0, 44.09081537009721, 0, 38.18376618407357];

simplex_nd :: (n: *Noise, x: [8] float32, lanes: s64) -> float32 {
    total := 0.0;

    for 0..lanes - 1 total += x[it];

    skewed := total * cast(float32) ND_SKEW[lanes];
    cell: [8] s32;
    fraction: [8] float32;
    sum_fraction: float32 = 0;

    for 0..lanes - 1 {
        cell[it], fraction[it] = split_cell(x[it] + skewed);
        sum_fraction += fraction[it];
    }

    // The offset of the sample from the cell's first corner, unskewed.
    shift := sum_fraction * cast(float32) ND_UNSKEW[lanes];
    inside: [8] float32;

    for 0..lanes - 1 inside[it] = fraction[it] - shift;

    // The axes, largest fraction first; equal fractions keep their order.
    order: [8] s64;

    for 0..lanes - 1 {
        k := it;

        while k > 0 && fraction[order[k - 1]] < fraction[it] {
            order[k] = order[k - 1];
            k -= 1;
        }

        order[k] = it;
    }

    step: [8] s32;
    value: float32 = 0;

    for corner: 0..lanes {
        if corner > 0 step[order[corner - 1]] = 1;

        pull := cast(float32) corner * cast(float32) ND_UNSKEW[lanes];
        distance_squared: float32 = 0;
        offset: [8] float32;

        for 0..lanes - 1 {
            offset[it] = inside[it] - (cast(float32) step[it] - pull);
            distance_squared += offset[it] * offset[it];
        }

        attn := 0.5 - distance_squared;

        if attn <= 0 continue;

        h := n.seed;
        for 0..lanes - 1 h = hash(cast,no_check(u32) (cell[it] + step[it]), h);

        along: float32 = 0;
        for 0..lanes - 1 along += ifx ((h >> cast(u32) it) & 1) == 0 then offset[it] else -offset[it];

        attn *= attn;
        value += attn * attn * along;
    }

    return value * cast(float32) ND_SCALE[lanes];
}
