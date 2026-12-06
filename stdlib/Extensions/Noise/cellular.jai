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
// most 2.07; in 4D `f1` is at most 2 and `f2` at most 2.30. `SQUARED` squares those bounds,
// `MANHATTAN` stays under 2, 3 or 4 (2D, 3D, 4D) for `f1` and 2.5, 3.5 or 4.5 for `f2`, and
// `CHEBYSHEV` stays under 1 for `f1` and 1.5 for `f2`.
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

// The nearest and second nearest feature points around a 2D, 3D or 4D `p`. Each cell has one
// feature point at a random place; `jitter` from 0 to 1 sets how far from the center of its cell it
// may stray (0 gives a regular grid, 1 the full cell). `f1` and `f2` are exact for every `jitter`
// and distance: the search covers the cell and its neighbours, then ring after ring of cells further
// out for as long as a cell in the next ring could still hold a point closer than the second best
// found. Cells whose nearest possible point is already too far are skipped without hashing them.
// With jitter 1 that is about the 3 by 3 (by 3 by 3) block around the sample plus a few cells.
//
// ```jai
// #import "Extensions/Linear";
// n := make_noise(8);
// c := cellular(*n, Vec3.{ 1.5, 2.5, 3.5 }, .MANHATTAN, 0.5);
// assert(c.f1 <= c.f2);
// assert(approx_equal(cellular(*n, Vec2.{ 4, 4 }, .EUCLIDEAN, 0).f1, 0.70710677, 1.0e-6)); // a regular grid
// assert(cellular(*n, Vec4.{ 1, 2, 3, 4 }).f1 <= 2);
// ```
cellular :: (n: *Noise, p: $V/Vec, distance := Cell_Distance.EUCLIDEAN, jitter: float32 = 1) -> Cellular #modify {
    return vector_is_float32(V, 2, 4);
} {
    at: [4] float32;
    for 0..V.N - 1 at[it] = p.e[it];

    return cellular_search(n, at, .[0, 0, 0, 0], V.N, distance, jitter);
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
    return vector_is_float32(V, 2, 4);
} {
    at: [4] float32;
    wrap: [4] s32;

    for 0..V.N - 1 {
        at[it] = p.e[it];
        wrap[it] = period.e[it];
    }

    return cellular_search(n, at, wrap, V.N, distance, jitter);
}

#scope_module

// How far the closest point of a cell `offset` cells from the sample's own can be along one axis:
// the point lies within half a `jitter` of its cell's center.
axis_reach :: inline (offset: s32, fraction: float32, jitter: float32) -> float32 {
    return max(Math.abs(cast(float32) offset + 0.5 - fraction) - jitter * 0.5, 0.0);
}

// Combines per-axis distances the way `distance` does; squares them for the two squared kinds.
combine_axes :: inline (total: float32, axis: float32, distance: Cell_Distance) -> float32 {
    if distance == .MANHATTAN return total + axis;
    if distance == .CHEBYSHEV return max(total, axis);

    return total + axis * axis;
}

// The feature point of a cell is its corner plus numbers from the cell's hash. `lanes` is the
// dimension, 2 to 4.
cellular_search :: (n: *Noise, at: [4] float32, period: [4] s32, lanes: s64, distance: Cell_Distance, jitter: float32) -> Cellular {
    SALTS :: u32.[0, 0x632be5ab, 0x2545f491, 0x7f4a7c15];

    j := clamp(jitter, 0.0, 1.0);

    cell: [4] s32;
    fraction: [4] float32;

    for 0..lanes - 1 cell[it], fraction[it] = split_cell(at[it]);

    best1: float32 = 1.0e30;
    best2: float32 = 1.0e30;
    best_id: u32 = 0;

    ring: s32 = 0;

    while true {
        if ring >= 2 {
            // A cell in this ring is `ring` cells away along some axis, so it is at least this
            // far; every later ring is farther still. Done once no ring cell can beat the second best.
            nearest: float32 = 1.0e30;

            for 0..lanes - 1 {
                nearest = min(nearest, min(axis_reach(ring, fraction[it], j), axis_reach(-ring, fraction[it], j)));
            }

            if combine_axes(0, nearest, distance) >= best2 break;
        }

        width := 2 * ring + 1;
        count := 1;

        for 1..lanes count *= width;

        for index: 0..count - 1 {
            offset: [4] s32;
            rest := index;
            edge := false;
            lower_bound: float32 = 0;

            for axis: 0..lanes - 1 {
                offset[axis] = cast(s32) (rest % width) - ring;
                rest /= width;

                if offset[axis] == ring || offset[axis] == -ring edge = true;

                lower_bound = combine_axes(lower_bound, axis_reach(offset[axis], fraction[axis], j), distance);
            }

            // Cells inside the ring were visited by an earlier ring.
            if !edge continue;

            if lower_bound >= best2 continue;

            wrapped: [4] s32;
            for 0..lanes - 1 wrapped[it] = wrap_cell(cell[it] + offset[it], period[it]);

            id: u32 = ---;

            if lanes == 4 {
                id = hash(IVec4.{ wrapped[0], wrapped[1], wrapped[2], wrapped[3] }, n.seed);
            } else {
                id = hash(IVec3.{ wrapped[0], wrapped[1], wrapped[2] }, n.seed);
            }

            // Where the feature point sits, relative to the sample.
            d: float32 = 0;

            for axis: 0..lanes - 1 {
                random := ifx axis == 0 then unit_float(id) else unit_float(finalize(id + SALTS[axis]));
                delta := cast(float32) offset[axis] + 0.5 + (random - 0.5) * j - fraction[axis];

                d = combine_axes(d, Math.abs(delta), distance);
            }

            if d < best1 {
                best2 = best1;
                best1 = d;
                best_id = id;
            } else if d < best2 {
                best2 = d;
            }
        }

        ring += 1;
    }

    if distance == .EUCLIDEAN {
        best1 = Math.sqrt(best1);
        best2 = Math.sqrt(best2);
    }

    return .{ best1, best2, best_id };
}
