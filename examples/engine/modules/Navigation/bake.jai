#scope_module

// Baking: triangles to a heightfield of spans, filters, erosion, regions and rectangles.

DIR_X :: s32.[-1, 0, 1, 0];
DIR_Z :: s32.[0, 1, 0, -1];
FAR_SPAN :: 0x7FFF;

// A convex polygon being cut by the rasterizer.
Clip_Poly :: struct {
    v: [12] Vec3;
    n: s32;
}

// A walkable span of the compact heightfield: the floor of one cell at one height.
Open_Span :: struct {
    x: s32; // grid cell, in the padded window
    z: s32;
    y: s32; // floor, in cell heights
    h: s32; // headroom, in cell heights
    top: float; // the exact floor height, in cell heights
    area: u8;
    region: s32;
    dist: s32;
    poly: s32; // the polygon covering it, -1 for none
    nbr: [4] s32; // neighbors in the four directions, -1 for none
}

// Working storage of a bake, reused from tile to tile.
Bake_Scratch :: struct {
    min_x: s32; // the window of grid cells being baked, with its border
    min_z: s32;
    width: s32;
    depth: s32;

    head: [..] s32;
    smin: [..] s32;
    smax: [..] s32;
    stop: [..] float;
    sarea: [..] u8;
    sdown: [..] s32; // top of the downward-facing part of the span, -1 for none
    snext: [..] s32;
    span_free: s32 = -1;
    span_count: s32;

    cell_start: [..] s32;
    cell_count: [..] s32;
    open: [..] Open_Span;
    stack: [..] s32;
    region_size: [..] s32;
    region_edge: [..] bool;
    rect: [..] s32;
}

// Frees the working storage.
free_scratch :: (s: *Bake_Scratch) {
    array_free(s.head);
    array_free(s.smin);
    array_free(s.smax);
    array_free(s.stop);
    array_free(s.sarea);
    array_free(s.sdown);
    array_free(s.snext);
    array_free(s.cell_start);
    array_free(s.cell_count);
    array_free(s.open);
    array_free(s.stack);
    array_free(s.region_size);
    array_free(s.region_edge);
    array_free(s.rect);
}

// The axis component of a vector.
axis_of :: inline (v: Vec3, axis: s32) -> float {
    if axis == 0 return v.x;
    if axis == 1 return v.y;
    return v.z;
}

// Cuts a convex polygon by the plane `axis == at`: what is at or below it goes to `below`, the rest
// to `above`.
split_poly :: (input: *Clip_Poly, below: *Clip_Poly, above: *Clip_Poly, at: float, axis: s32) {
    d: [12] float;
    for i: 0..input.n - 1 d[i] = at - axis_of(input.v[i], axis);

    m: s32 = 0;
    n: s32 = 0;
    j := input.n - 1;

    for i: 0..input.n - 1 {
        ina := d[j] >= 0;
        inb := d[i] >= 0;

        if ina != inb {
            s := d[i] / (d[i] - d[j]);
            p := input.v[i] + (input.v[j] - input.v[i]) * s;

            below.v[m] = p;
            above.v[n] = p;
            m += 1;
            n += 1;

            if d[i] > 0 {
                below.v[m] = input.v[i];
                m += 1;
            } else if d[i] < 0 {
                above.v[n] = input.v[i];
                n += 1;
            }
        } else {
            if d[i] >= 0 {
                below.v[m] = input.v[i];
                m += 1;

                if d[i] != 0 {
                    j = i;
                    continue;
                }
            }

            above.v[n] = input.v[i];
            n += 1;
        }

        j = i;
    }

    below.n = m;
    above.n = n;
}

// Adds a span to a column, merging it with the spans it overlaps. Where the merged spans' tops are
// within `threshold` of each other the walkable area wins.
add_span :: (s: *Bake_Scratch, column: s32, lo: s32, hi: s32, top: float, area: u8, down: bool, threshold: s32) {
    index: s32;

    if s.span_free >= 0 {
        index = s.span_free;
        s.span_free = s.snext[index];
    } else {
        index = cast(s32) s.smin.count;
        array_add(*s.smin, 0);
        array_add(*s.smax, 0);
        array_add(*s.stop, 0);
        array_add(*s.sarea, 0);
        array_add(*s.sdown, -1);
        array_add(*s.snext, -1);
    }

    s.smin[index] = lo;
    s.smax[index] = hi;
    s.stop[index] = top;
    s.sarea[index] = area;
    s.sdown[index] = ifx down then hi else -1;
    s.span_count += 1;

    previous: s32 = -1;
    current := s.head[column];

    while current >= 0 {
        if s.smin[current] > s.smax[index] break;

        if s.smax[current] < s.smin[index] {
            previous = current;
            current = s.snext[current];
            continue;
        }

        // The merged span has the area of whichever top is higher; close tops let the walkable one win.
        if abs(s.smax[index] - s.smax[current]) <= threshold s.sarea[index] = max(s.sarea[index], s.sarea[current]);
        else if s.smax[current] > s.smax[index] s.sarea[index] = s.sarea[current];

        if s.smin[current] < s.smin[index] s.smin[index] = s.smin[current];
        if s.smax[current] > s.smax[index] s.smax[index] = s.smax[current];
        if s.stop[current] > s.stop[index] s.stop[index] = s.stop[current];
        if s.sdown[current] > s.sdown[index] s.sdown[index] = s.sdown[current];

        next := s.snext[current];

        s.snext[current] = s.span_free;
        s.span_free = current;
        s.span_count -= 1;

        if previous >= 0 s.snext[previous] = next;
        else s.head[column] = next;

        current = next;
    }

    if previous >= 0 {
        s.snext[index] = s.snext[previous];
        s.snext[previous] = index;
    } else {
        s.snext[index] = s.head[column];
        s.head[column] = index;
    }
}

// Rasterizes one triangle given in grid space (x, z in cells of the window, y in cell heights).
rasterize_triangle :: (s: *Bake_Scratch, a: Vec3, b: Vec3, c: Vec3, area: u8, down: bool, threshold: s32) {
    lo := min(a, min(b, c));
    hi := max(a, max(b, c));

    if hi.x < 0 || lo.x >= cast(float) s.width || hi.z < 0 || lo.z >= cast(float) s.depth return;

    // Row -1 and column -1 are cut off and dropped, so that the polygon is clipped at the window.
    z0 := clamp(cast(s32) floor(lo.z), -1, s.depth - 1);
    z1 := clamp(cast(s32) floor(hi.z), 0, s.depth - 1);

    rest: Clip_Poly;
    row: Clip_Poly;
    beyond: Clip_Poly;
    run: Clip_Poly;
    cell: Clip_Poly;
    tail: Clip_Poly;

    rest.v[0] = a;
    rest.v[1] = b;
    rest.v[2] = c;
    rest.n = 3;

    for z: z0..z1 {
        split_poly(*rest, *row, *beyond, cast(float) (z + 1), 2);
        rest = beyond;

        if z < 0 || row.n < 3 continue;

        min_x := row.v[0].x;
        max_x := row.v[0].x;

        for i: 1..row.n - 1 {
            min_x = min(min_x, row.v[i].x);
            max_x = max(max_x, row.v[i].x);
        }

        x0 := clamp(cast(s32) floor(min_x), -1, s.width - 1);
        x1 := clamp(cast(s32) floor(max_x), 0, s.width - 1);

        run = row;

        for x: x0..x1 {
            split_poly(*run, *cell, *tail, cast(float) (x + 1), 0);
            run = tail;

            if x < 0 || cell.n < 3 continue;

            lo_y := cell.v[0].y;
            hi_y := cell.v[0].y;

            for i: 1..cell.n - 1 {
                lo_y = min(lo_y, cell.v[i].y);
                hi_y = max(hi_y, cell.v[i].y);
            }

            ismin := max(0, cast(s32) floor(lo_y + 0.001));
            ismax := max(ismin, cast(s32) ceil(hi_y - 0.001));

            add_span(s, x + z * s.width, ismin, ismax, hi_y, area, down, threshold);
        }
    }
}

// Walkable spans just above a blocked span that an agent can step onto take its area, so that
// curbs and the lips of obstacles do not cut the floor.
filter_low_hanging :: (s: *Bake_Scratch, climb: s32) {
    for column: 0..s.width * s.depth - 1 {
        previous_walkable := false;
        previous_area: u8 = NAV_AREA_NONE;
        previous_max: s32 = 0;

        i := s.head[column];

        while i >= 0 {
            walkable := s.sarea[i] != NAV_AREA_NONE;

            if !walkable && previous_walkable && abs(s.smax[i] - previous_max) <= climb {
                s.sarea[i] = previous_area;
            }

            // The flag is copied before it is changed, so a step cannot carry past a second blocked span.
            previous_walkable = walkable;
            previous_area = s.sarea[i];
            previous_max = s.smax[i];
            i = s.snext[i];
        }
    }
}

// Removes walkable spans at ledges (a drop of more than `climb` next to them) and on ground too
// steep or too uneven to walk, judged by the heights of the neighboring columns.
filter_ledges :: (s: *Bake_Scratch, climb: s32, height: s32) {
    for z: 0..s.depth - 1 for x : 0..s.width - 1 {
        i := s.head[x + z * s.width];

        while i >= 0 {
            defer i = s.snext[i];
            if s.sarea[i] == NAV_AREA_NONE continue;

            bottom := s.smax[i];
            top: s32 = ifx s.snext[i] >= 0 then s.smin[s.snext[i]] else 0xFFFF;

            lowest: s32 = 0xFFFF;
            access_min := s.smax[i];
            access_max := s.smax[i];

            for dir: 0..3 {
                nx := x + DIR_X[dir];
                nz := z + DIR_Z[dir];

                if nx < 0 || nz < 0 || nx >= s.width || nz >= s.depth {
                    lowest = min(lowest, -climb - bottom);
                    continue;
                }

                n := s.head[nx + nz * s.width];

                // The gap between the floor under the neighbor column and its first span.
                n_bottom := -climb;
                n_top: s32 = ifx n >= 0 then s.smin[n] else 0xFFFF;

                if min(top, n_top) - max(bottom, n_bottom) > height lowest = min(lowest, n_bottom - bottom);

                while n >= 0 {
                    n_bottom = s.smax[n];
                    n_top = ifx s.snext[n] >= 0 then s.smin[s.snext[n]] else 0xFFFF;

                    if min(top, n_top) - max(bottom, n_bottom) > height {
                        lowest = min(lowest, n_bottom - bottom);

                        if abs(n_bottom - bottom) <= climb {
                            access_min = min(access_min, n_bottom);
                            access_max = max(access_max, n_bottom);
                        }
                    }

                    n = s.snext[n];
                }
            }

            if lowest < -climb s.sarea[i] = NAV_AREA_NONE;
            else if access_max - access_min > climb s.sarea[i] = NAV_AREA_NONE;
        }
    }
}

// Removes walkable spans with less than `height` of room above them. A span whose top is the
// underside of a solid (a downward-facing surface at its height) has no room at all: that is the
// floor under a box.
filter_low_height :: (s: *Bake_Scratch, height: s32) {
    for column: 0..s.width * s.depth - 1 {
        i := s.head[column];

        while i >= 0 {
            top: s32 = ifx s.snext[i] >= 0 then s.smin[s.snext[i]] else 0xFFFF;
            if top - s.smax[i] < height s.sarea[i] = NAV_AREA_NONE;
            if s.sdown[i] >= 0 && s.sdown[i] >= s.smax[i] - 1 s.sarea[i] = NAV_AREA_NONE;
            i = s.snext[i];
        }
    }
}

// Blocks or repaints the spans inside each box.
apply_boxes :: (s: *Bake_Scratch, boxes: [] Nav_Box, origin: Vec3, cs: float, ch: float) {
    for box: boxes {
        // The box's extent on the ground, from its rotated corners.
        lo := Vec3.{ FLOAT_MAX, FLOAT_MAX, FLOAT_MAX };
        hi := Vec3.{ -FLOAT_MAX, -FLOAT_MAX, -FLOAT_MAX };

        for corner: 0..7 {
            local := Vec3.{
                ifx corner & 1 then box.half.x else -box.half.x,
                ifx corner & 2 then box.half.y else -box.half.y,
                ifx corner & 4 then box.half.z else -box.half.z,
            };
            p := box.center + box.rotation * local;

            lo = min(lo, p);
            hi = max(hi, p);
        }

        x0 := max(0, cast(s32) floor((lo.x - origin.x) / cs) - s.min_x);
        x1 := min(s.width - 1, cast(s32) floor((hi.x - origin.x) / cs) - s.min_x);
        z0 := max(0, cast(s32) floor((lo.z - origin.z) / cs) - s.min_z);
        z1 := min(s.depth - 1, cast(s32) floor((hi.z - origin.z) / cs) - s.min_z);

        inverse := conjugate(box.rotation);

        for z: z0..z1 for x : x0..x1 {
            i := s.head[x + z * s.width];

            while i >= 0 {
                defer i = s.snext[i];
                if s.sarea[i] == NAV_AREA_NONE && box.area != NAV_AREA_NONE continue;

                p := Vec3.{
                    origin.x + (cast(float) (x + s.min_x) + 0.5) * cs,
                    origin.y + s.stop[i] * ch,
                    origin.z + (cast(float) (z + s.min_z) + 0.5) * cs,
                };
                local := inverse * (p - box.center);

                if abs(local.x) <= box.half.x && abs(local.z) <= box.half.z
                   && local.y >= -box.half.y - ch && local.y <= box.half.y + ch {
                    s.sarea[i] = box.area;
                }
            }
        }
    }
}

// Turns the spans left walkable into the compact heightfield and joins neighbors an agent can
// walk between.
build_compact :: (s: *Bake_Scratch, climb: s32, height: s32) {
    columns := s.width * s.depth;

    array_resize(*s.cell_start, columns);
    array_resize(*s.cell_count, columns);
    s.open.count = 0;

    for z: 0..s.depth - 1 for x : 0..s.width - 1 {
        column := x + z * s.width;
        s.cell_start[column] = cast(s32) s.open.count;
        count: s32 = 0;

        i := s.head[column];

        while i >= 0 {
            if s.sarea[i] != NAV_AREA_NONE {
                span: Open_Span;
                span.x = x;
                span.z = z;
                span.y = s.smax[i];
                span.h = ifx s.snext[i] >= 0 then s.smin[s.snext[i]] - s.smax[i] else FAR_SPAN;
                span.top = s.stop[i];
                span.area = s.sarea[i];
                span.region = -1;
                span.poly = -1;
                for d: 0..3 span.nbr[d] = -1;

                array_add(*s.open, span);
                count += 1;
            }

            i = s.snext[i];
        }

        s.cell_count[column] = count;
    }

    for *span, index: s.open {
        for dir: 0..3 {
            nx := span.x + DIR_X[dir];
            nz := span.z + DIR_Z[dir];

            if nx < 0 || nz < 0 || nx >= s.width || nz >= s.depth continue;

            column := nx + nz * s.width;
            first := s.cell_start[column];

            for k: 0..s.cell_count[column] - 1 {
                other := *s.open[first + k];
                bottom := max(span.y, other.y);
                ceiling := min(span.y + span.h, other.y + other.h);

                if ceiling - bottom >= height && abs(other.y - span.y) <= climb {
                    span.nbr[dir] = first + k;
                    break;
                }
            }
        }
    }
}

// Removes walkable spans closer than `radius` cells to the edge of the walkable ground, with a
// chamfer distance (2 per step, 3 per diagonal).
erode :: (s: *Bake_Scratch, radius: s32) {
    if radius <= 0 return;

    for *span: s.open {
        count := 0;
        for d: 0..3 if span.nbr[d] >= 0 count += 1;
        span.dist = ifx count == 4 then cast(s32) 0xFFFF else 0;
    }

    // Forward pass: from the minimum corner.
    for z: 0..s.depth - 1 for x : 0..s.width - 1 {
        column := x + z * s.width;
        first := s.cell_start[column];

        for k: 0..s.cell_count[column] - 1 {
            i := first + k;
            span := *s.open[i];

            if span.nbr[0] >= 0 {
                n := s.open[span.nbr[0]];
                span.dist = min(span.dist, n.dist + 2);
                if n.nbr[3] >= 0 span.dist = min(span.dist, s.open[n.nbr[3]].dist + 3);
            }

            if span.nbr[3] >= 0 {
                n := s.open[span.nbr[3]];
                span.dist = min(span.dist, n.dist + 2);
                if n.nbr[2] >= 0 span.dist = min(span.dist, s.open[n.nbr[2]].dist + 3);
            }
        }
    }

    // Backward pass: from the maximum corner.
    z := s.depth - 1;
    while z >= 0 {
        x := s.width - 1;
        while x >= 0 {
            column := x + z * s.width;
            first := s.cell_start[column];

            k := s.cell_count[column] - 1;

            while k >= 0 {
                span := *s.open[first + k];

                if span.nbr[2] >= 0 {
                    n := s.open[span.nbr[2]];
                    span.dist = min(span.dist, n.dist + 2);
                    if n.nbr[1] >= 0 span.dist = min(span.dist, s.open[n.nbr[1]].dist + 3);
                }

                if span.nbr[1] >= 0 {
                    n := s.open[span.nbr[1]];
                    span.dist = min(span.dist, n.dist + 2);
                    if n.nbr[2] >= 0 span.dist = min(span.dist, s.open[n.nbr[2]].dist + 3);
                }

                k -= 1;
            }

            x -= 1;
        }

        z -= 1;
    }

    for *span: s.open if span.dist < radius * 2 span.area = NAV_AREA_NONE;
}

// Labels connected walkable spans and removes regions smaller than `min_cells` that do not reach
// the edge of the window (those may continue in the next tile). Returns how many regions remain.
label_regions :: (s: *Bake_Scratch, min_cells: s32, grid_width: s32, grid_depth: s32) -> s32 {
    s.region_size.count = 0;
    s.region_edge.count = 0;
    for *span: s.open span.region = -1;

    for *seed, seed_index: s.open {
        if seed.area == NAV_AREA_NONE || seed.region >= 0 continue;

        id := cast(s32) s.region_size.count;
        size: s32 = 0;
        edge := false;

        s.stack.count = 0;
        array_add(*s.stack, cast(s32) seed_index);
        seed.region = id;

        while s.stack.count > 0 {
            i := s.stack[s.stack.count - 1];

            s.stack.count -= 1;
            span := *s.open[i];

            size += 1;

            if (span.x == 0 && s.min_x > 0) || (span.z == 0 && s.min_z > 0)
               || (span.x == s.width - 1 && s.min_x + s.width < grid_width)
               || (span.z == s.depth - 1 && s.min_z + s.depth < grid_depth) edge = true;

            for d: 0..3 {
                n := span.nbr[d];
                if n < 0 continue;

                other := *s.open[n];
                if other.area == NAV_AREA_NONE || other.region >= 0 continue;

                other.region = id;
                array_add(*s.stack, n);
            }
        }

        array_add(*s.region_size, size);
        array_add(*s.region_edge, edge);
    }

    kept: s32 = 0;

    for size, id: s.region_size {
        if size >= min_cells || s.region_edge[id] kept += 1;
        else s.region_size[id] = 0; // dropped
    }

    for *span: s.open {
        if span.area == NAV_AREA_NONE || span.region < 0 continue;
        if s.region_size[span.region] == 0 span.area = NAV_AREA_NONE;
    }

    return kept;
}

// A plane `y = c + a * i + b * k` through the floors of a block of cells, `i` and `k` counted in
// cells from the first one.
Plane_Fit :: struct {
    c: float;
    a: float;
    b: float;
    ok: bool; // every cell is within the tolerance
}

// Fits a plane to the floors of the `w` by `h` block of spans in `s.rect` (rows `stride` apart).
fit_plane :: (s: *Bake_Scratch, w: s32, h: s32, stride: s32, ch: float, tolerance: float) -> Plane_Fit {
    base := s.open[s.rect[0]].top;

    n: float64 = 0;
    sx: float64 = 0;
    sz: float64 = 0;
    sxx: float64 = 0;
    sxz: float64 = 0;
    szz: float64 = 0;
    sy: float64 = 0;
    sxy: float64 = 0;
    szy: float64 = 0;

    for k: 0..h - 1 for i : 0..w - 1 {
        y := cast(float64) ((s.open[s.rect[i + k * stride]].top - base) * ch);
        fi := cast(float64) i;
        fk := cast(float64) k;

        n += 1;
        sx += fi;
        sz += fk;
        sxx += fi * fi;
        sxz += fi * fk;
        szz += fk * fk;
        sy += y;
        sxy += fi * y;
        szy += fk * y;
    }

    c := sy / n;
    a: float64 = 0;
    b: float64 = 0;

    if w > 1 && h > 1 {
        det := n * (sxx * szz - sxz * sxz) - sx * (sx * szz - sxz * sz) + sz * (sx * sxz - sxx * sz);
        if abs(det) > 0.000001 {
            c = (sy * (sxx * szz - sxz * sxz) - sx * (sxy * szz - sxz * szy) + sz * (sxy * sxz - sxx * szy)) / det;
            a = (n * (sxy * szz - sxz * szy) - sy * (sx * szz - sxz * sz) + sz * (sx * szy - sxy * sz)) / det;
            b = (n * (sxx * szy - sxy * sxz) - sx * (sx * szy - sxy * sz) + sy * (sx * sxz - sxx * sz)) / det;
        }
    } else if w > 1 {
        det := n * sxx - sx * sx;
        if abs(det) > 0.000001 {
            c = (sy * sxx - sx * sxy) / det;
            a = (n * sxy - sx * sy) / det;
        }
    } else if h > 1 {
        det := n * szz - sz * sz;
        if abs(det) > 0.000001 {
            c = (sy * szz - sz * szy) / det;
            b = (n * szy - sz * sy) / det;
        }
    }

    fit := Plane_Fit.{ c = cast(float) c, a = cast(float) a, b = cast(float) b, ok = true };

    for k: 0..h - 1 for i : 0..w - 1 {
        y := (s.open[s.rect[i + k * stride]].top - base) * ch;
        predicted := fit.c + fit.a * cast(float) i + fit.b * cast(float) k;
        if abs(y - predicted) > tolerance fit.ok = false;
    }

    return fit;
}

// Cuts the walkable spans inside the cell range into rectangles, each following the floor, and
// adds them to the tile.
make_rectangles :: (mesh: *Nav_Mesh, s: *Bake_Scratch, tile: *Nav_Tile, ix0: s32, iz0: s32, ix1: s32, iz1: s32, stats: *Nav_Bake_Stats) {
    side := max(1, mesh.settings.max_polygon_cells);

    array_resize(*s.rect, side * side);

    for gz: iz0..iz1 - 1 for gx : ix0..ix1 - 1 {
        column := (gx - s.min_x) + (gz - s.min_z) * s.width;
        first := s.cell_start[column];

        for k: 0..s.cell_count[column] - 1 {
            seed := first + k;
            if s.open[seed].area == NAV_AREA_NONE || s.open[seed].poly >= 0 continue;

            // At most `side` cells each way, and not past the range.
            w, h, plane := grow_rectangle(s, seed, side, min(side, ix1 - gx), min(side, iz1 - gz), mesh.settings.cell_height, mesh.settings.flatness);

            add_rectangle(mesh, s, tile, seed, gx, gz, w, h, side, plane);
            stats.polygons += 1;
        }
    }
}

// Grows a rectangle of free spans of the seed's area from `seed` toward +x and +z, up to
// `max_w` by `max_h` cells, while the floor stays within `flatness` of a plane. The spans are
// left in `s.rect`, rows `stride` apart.
grow_rectangle :: (s: *Bake_Scratch, seed: s32, stride: s32, max_w: s32, max_h: s32, ch: float, flatness: float) -> w: s32, h: s32, plane: Plane_Fit {
    w: s32 = 1;
    h: s32 = 1;

    s.rect[0] = seed;
    plane := Plane_Fit.{ ok = true };

    growing := true;

    while growing {
        growing = false;

        if w < max_w && collect_column(s, w, h, stride) {
            fit := fit_plane(s, w + 1, h, stride, ch, flatness);
            if fit.ok {
                w += 1;
                plane = fit;
                growing = true;
            }
        }

        if h < max_h && collect_row(s, w, h, stride) {
            fit := fit_plane(s, w, h + 1, stride, ch, flatness);
            if fit.ok {
                h += 1;
                plane = fit;
                growing = true;
            }
        }
    }

    if w == 1 && h == 1 plane = fit_plane(s, 1, 1, stride, ch, flatness);

    return w, h, plane;
}

// Fills column `w` of the `w` by `h` rectangle in `s.rect` with the +x neighbors of column
// `w - 1`. False when one is missing, taken or of another area, or the column is not connected.
collect_column :: (s: *Bake_Scratch, w: s32, h: s32, stride: s32) -> bool {
    area := s.open[s.rect[0]].area;

    for r: 0..h - 1 {
        n := s.open[s.rect[(w - 1) + r * stride]].nbr[2];
        if n < 0 || s.open[n].area != area || s.open[n].poly >= 0 return false;
        if r > 0 && s.open[s.rect[w + (r - 1) * stride]].nbr[1] != n return false;

        s.rect[w + r * stride] = n;
    }

    return true;
}

// Fills row `h` of the `w` by `h` rectangle in `s.rect` with the +z neighbors of row `h - 1`.
// False when one is missing, taken or of another area, or the row is not connected.
collect_row :: (s: *Bake_Scratch, w: s32, h: s32, stride: s32) -> bool {
    area := s.open[s.rect[0]].area;

    for q: 0..w - 1 {
        n := s.open[s.rect[q + (h - 1) * stride]].nbr[1];
        if n < 0 || s.open[n].area != area || s.open[n].poly >= 0 return false;
        if q > 0 && s.open[s.rect[q - 1 + h * stride]].nbr[2] != n return false;

        s.rect[q + h * stride] = n;
    }

    return true;
}

// Adds the `w` by `h` rectangle in `s.rect`, with its first cell at (`gx`, `gz`), to the tile as
// a polygon on `plane`, and marks its spans as covered.
add_rectangle :: (mesh: *Nav_Mesh, s: *Bake_Scratch, tile: *Nav_Tile, seed: s32, gx: s32, gz: s32, w: s32, h: s32, stride: s32, plane: Plane_Fit) {
    cs := mesh.settings.cell_size;
    ch := mesh.settings.cell_height;

    poly_index := cast(s32) tile.polys.count;

    for r: 0..h - 1 for q : 0..w - 1 s.open[s.rect[q + r * stride]].poly = poly_index;

    // Corners, counter-clockwise seen from above, on the plane.
    x0 := mesh.origin.x + cast(float) gx * cs;
    z0 := mesh.origin.z + cast(float) gz * cs;
    x1 := mesh.origin.x + cast(float) (gx + w) * cs;
    z1 := mesh.origin.z + cast(float) (gz + h) * cs;

    seed_top := mesh.origin.y + s.open[s.rect[0]].top * ch;
    slope_x := plane.a / cs;
    slope_z := plane.b / cs;
    cx := x0 + cs * 0.5; // the plane is measured from the first cell's center
    cz := z0 + cs * 0.5;

    poly: Nav_Poly;
    poly.first_vertex = cast(s32) tile.vertices.count;
    poly.vertex_count = 4;
    poly.area = s.open[seed].area;
    poly.tile = cast(s32) (tile.z * mesh.tiles_x + tile.x);
    poly.region = s.open[seed].region;
    poly.cells[0] = gx;
    poly.cells[1] = gz;
    poly.cells[2] = gx + w - 1;
    poly.cells[3] = gz + h - 1;
    poly.slope = .{ slope_x, slope_z };

    corners := Vec2.[.{ x0, z0 }, .{ x1, z0 }, .{ x1, z1 }, .{ x0, z1 }];
    bounds: Aabb3;

    for c: corners {
        y := seed_top + plane.c + slope_x * (c.x - cx) + slope_z * (c.y - cz);
        v := Vec3.{ c.x, y, c.y };
        array_add(*tile.vertices, v);
        bounds = merge(bounds, v);
    }

    poly.bounds = bounds;
    mid_x := (x0 + x1) * 0.5;
    mid_z := (z0 + z1) * 0.5;

    poly.center = .{ mid_x, seed_top + plane.c + slope_x * (mid_x - cx) + slope_z * (mid_z - cz), mid_z };

    array_add(*tile.polys, poly);
}
