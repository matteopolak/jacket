// Cellular (Worley) noise: scatter one random point in every cell of a grid and measure the
// distance from the sample to the nearest points. The nearest distance, `f1`, looks like bubbles or
// cells; `f2 - f1` is zero on the borders between cells and gives cracks, scales and stone walls.

// How distance is measured. `EUCLIDEAN` is the straight-line distance, round cells. `SQUARED` is its
// square: cheaper, with sharper cell centers. `MANHATTAN` adds the axis distances, giving diamond
// cells. `CHEBYSHEV` takes the largest axis distance, giving square cells.
Cell_Distance :: enum u8 {
    EUCLIDEAN;
    SQUARED;
    MANHATTAN;
    CHEBYSHEV;
}

// What [cellular] finds at a sample point: the distance to the nearest feature point, the distance
// to the second nearest, and a number that identifies the nearest point's cell.
//
// - `f1` is 0 at a feature point and grows away from it.
// - `f2` is never smaller than `f1`; `f2 - f1` is 0 on the border between two cells.
// - `id` is the [hash] of the nearest point's cell, so it is stable and different for every cell:
//   use `unit_float(id)` for a random brightness per cell. In a tiled sample, cells that repeat
//   share an id.
//
// Distances are in cell units for the chosen [Cell_Distance]. For `jitter` 1 and the default
// distance, in 2D `f1` is at most 1.42 and `f2` at most 1.81; in 3D `f1` is at most 1.74 and `f2` at
// most 2.07. `SQUARED` squares those bounds, `MANHATTAN` stays under 2 (2D) or 3 (3D) for `f1` and
// 2.5 or 3.5 for `f2`, and `CHEBYSHEV` stays under 1 for `f1` and 1.5 for `f2`.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(8);
// c := cellular(*n, Vec2.{ 3.2, 7.7 });
// assert(c.f1 >= 0 && c.f1 <= c.f2);
// edge := c.f2 - c.f1; // 0 on cell borders
// assert(edge >= 0);
// ```
Cellular :: struct {
    f1: float32;
    f2: float32;
    id: u32;
}

// ---- Sampling ----

// The nearest and second nearest feature points around a 2D or 3D `p`. Each cell has one feature
// point at a random place; `jitter` from 0 to 1 sets how far from the center of its cell it may
// stray (0 gives a regular grid, 1 the full cell). The cells within one cell of the sample's own
// are searched: 3 by 3 in 2D, 3 by 3 by 3 in 3D. That covers every point within 1 unit, so `f1` and
// `f2` are exact whenever they are at most 1 (squared: at most 1). Beyond that a point in the next
// ring can, rarely, be closer than the one found, so `f2` is then slightly too large and not quite
// continuous. `f1` was exact in every sample of tens of thousands.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(8);
// c := cellular(*n, Vec3.{ 1.5, 2.5, 3.5 }, .MANHATTAN, 0.5);
// assert(c.f1 <= c.f2);
// assert(approx_equal(cellular(*n, Vec2.{ 4, 4 }, .EUCLIDEAN, 0).f1, 0.70710677, 1.0e-6)); // a regular grid
// ```
cellular :: (n: *Noise, p: $V/Vec, distance := Cell_Distance.EUCLIDEAN, jitter: float32 = 1) -> Cellular #modify {
    return vector_is_float32(V, 2, 3);
} {
    #if V.N == 2 return cellular_search(n, p.x, p.y, 0, 0, 0, 0, distance, jitter, false);
    else return cellular_search(n, p.x, p.y, p.z, 0, 0, 0, distance, jitter, true);
}

// Cellular noise that repeats: the cells of `period` along each axis are the same as the ones at the
// start, so a texture of `period` cells tiles. Each period is a whole number of cells, at least 1.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(8);
// a := cellular_tiled(*n, Vec2.{ 0.4, 0.6 }, IVec2.{ 4, 4 });
// b := cellular_tiled(*n, Vec2.{ 4.4, 4.6 }, IVec2.{ 4, 4 });
// assert(approx_equal(a.f1, b.f1, 1.0e-5) && a.id == b.id);
// ```
cellular_tiled :: (n: *Noise, p: $V/Vec, period: Vec(V.N, s32), distance := Cell_Distance.EUCLIDEAN, jitter: float32 = 1) -> Cellular #modify {
    return vector_is_float32(V, 2, 3);
} {
    #if V.N == 2 return cellular_search(n, p.x, p.y, 0, period.x, period.y, 0, distance, jitter, false);
    else return cellular_search(n, p.x, p.y, p.z, period.x, period.y, period.z, distance, jitter, true);
}

#scope_module

// The feature point of a cell is its corner plus three numbers from the cell's hash.
cellular_search :: (n: *Noise, x: float32, y: float32, z: float32, period_x: s32, period_y: s32, period_z: s32, distance: Cell_Distance, jitter: float32, three_d: bool) -> Cellular {
    j := clamp(jitter, 0.0, 1.0);

    cx, fx := split_cell(x);
    cy, fy := split_cell(y);
    cz: s32 = 0;
    fz: float32 = 0;

    if three_d cz, fz = split_cell(z);

    best1 := 1.0e30;
    best2 := 1.0e30;
    best_id: u32 = 0;

    reach_z: s32 = 0;

    if three_d reach_z = 1;

    for dz: -reach_z..reach_z {
        for dy: -1..1 {
            for dx: -1..1 {
                cell := IVec3.{ wrap_cell(cx + cast(s32) dx, period_x), wrap_cell(cy + cast(s32) dy, period_y), wrap_cell(cz + cast(s32) dz, period_z) };
                id := hash(cell, n.seed);

                // Where the feature point sits, relative to the sample.
                px := cast(float32) dx + 0.5 + (unit_float(id) - 0.5) * j - fx;
                py := cast(float32) dy + 0.5 + (unit_float(finalize(id + 0x632be5ab)) - 0.5) * j - fy;
                pz: float32 = 0;

                if three_d pz = cast(float32) dz + 0.5 + (unit_float(finalize(id + 0x2545f491)) - 0.5) * j - fz;

                d: float32 = ---;

                if distance == .MANHATTAN {
                    d = Math.abs(px) + Math.abs(py) + Math.abs(pz);
                } else if distance == .CHEBYSHEV {
                    d = max(Math.abs(px), max(Math.abs(py), Math.abs(pz)));
                } else {
                    d = px * px + py * py + pz * pz;
                }

                if d < best1 {
                    best2 = best1;
                    best1 = d;
                    best_id = id;
                } else if d < best2 {
                    best2 = d;
                }
            }
        }
    }

    if distance == .EUCLIDEAN {
        best1 = Math.sqrt(best1);
        best2 = Math.sqrt(best2);
    }

    return .{ best1, best2, best_id };
}
