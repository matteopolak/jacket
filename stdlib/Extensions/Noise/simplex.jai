// Simplex-style noise after OpenSimplex2F by KdotJPG (CC0, https://github.com/KdotJPG/OpenSimplex2):
// standard simplex noise in 2D, a body-centered cubic lattice in 3D and five shifted copies of the
// A4 lattice in 4D. Unlike gradient noise it has no visible axis-aligned grain. With seed `s` the
// values match the reference implementation's `noise2`, `noise3_Classic` and `noise4_Classic` for
// seed `s`, to float32 precision.

// ---- Sampling ----

// Smooth noise in [-1, 1] at a 2D, 3D or 4D point. It has no grain along the axes, which makes it
// the better choice for terrain seen from above, clouds and anything where a repeating square
// pattern would show. It costs a little more than [gradient_noise] in 2D and 3D, and less in 4D.
// Features are about one unit wide. Unlike gradient noise it is not 0 at whole numbers.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(1);
// v := simplex_noise(*n, Vec2.{ 10.25, 3.5 });
// assert(v >= -1 && v <= 1 && v == simplex_noise(*n, Vec2.{ 10.25, 3.5 }));
// assert(simplex_noise(*n, Vec3.{ 1, 2, 3 }) != simplex_noise(*n, Vec3.{ 1, 2, 3.5 }));
// ```
simplex_noise :: (n: *Noise, p: $V/Vec) -> float32 #modify {
    return vector_is_float32(V, 2, 4);
} {
    #if V.N == 2 return simplex2(n, p.x, p.y);
    else #if V.N == 3 return simplex3(n, p.x, p.y, p.z);
    else return simplex4(n, p.x, p.y, p.z, p.w);
}

// 2D simplex noise that repeats: the value at `p` equals the value at `p + .{ period.x, 0 }` and at
// `p + .{ 0, period.y }`. The periods are in the same units as `p` (not whole cells) and must be
// positive. It samples 4D noise on a torus, so it costs about as much as [simplex_noise] in 4D and
// its features are the same size as in the untiled form.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(2);
// a := simplex_noise_tiled(*n, Vec2.{ 1.5, 2.25 }, Vec2.{ 8, 6 });
// b := simplex_noise_tiled(*n, Vec2.{ 9.5, 8.25 }, Vec2.{ 8, 6 });
// assert(approx_equal(a, b, 1.0e-4));
// ```
simplex_noise_tiled :: (n: *Noise, p: Vec2, period: Vec2) -> float32 {
    // The two circles have circumference `period`, so a step of 1 along the torus is a step of 1
    // in the plane.
    turn := 2 * Math.PI;
    radius_x := period.x / turn;
    radius_y := period.y / turn;
    angle_x := p.x / radius_x;
    angle_y := p.y / radius_y;

    return simplex4(n, radius_x * Math.cos(angle_x), radius_x * Math.sin(angle_x), radius_y * Math.cos(angle_y), radius_y * Math.sin(angle_y));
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
UNSKEW2 :: -0.211324865405187;

// The three lattice points around a cell, as (x, y) steps; the cell's upper or lower triangle
// picks which three of the four are used.
SIMPLEX2_POINTS :: s32.[1, 0, 0, 0, 1, 1, 0, 1];

simplex2 :: (n: *Noise, x: float32, y: float32) -> float32 {
    s := cast(float32) SKEW2 * (x + y);
    xs := x + s;
    ys := y + s;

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

simplex3 :: (n: *Noise, x: float32, y: float32, z: float32) -> float32 {
    // The orthonormal rotation that makes the two cubic lattices of the reference.
    r := (2.0 / 3.0) * (x + y + z);
    xr := r - x;
    yr := r - y;
    zr := r - z;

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

simplex4 :: (n: *Noise, x: float32, y: float32, z: float32, w: float32) -> float32 {
    s := cast(float32) UNSKEW4 * (x + y + z + w);
    xs := x + s;
    ys := y + s;
    zs := z + s;
    ws := w + s;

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
