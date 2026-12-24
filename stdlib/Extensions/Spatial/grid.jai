// The uniform grid: a spatial hash from cells to the items whose boxes touch them.

// ---- Setup ----

// Makes the grid empty, with square cells of side `cell_size`, which allocates through `allocator`
// from now on (`context.allocator` by default). Pick a cell about the size of a typical item; much
// smaller cells make big items cost many cells, much larger ones make a query test many items. Call
// [free] to free it. Calling `init` on a grid that holds items leaks them: [free] it first.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(3, float32, int);
// init(*grid, 4);
// defer free(*grid);
// assert(grid.count == 0 && grid.cell_size == 4);
// ```
init :: (grid: *$G/Grid, cell_size: G.T, allocator: Allocator = context.allocator) {
    assert(cell_size > 0, "Spatial: a grid's cell size must be positive");
    grid.* = .{};
    grid.cell_size = cell_size;
    grid.allocator = allocator;
}

// Frees everything the grid holds. It can be set up again with [init].
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(2, float32, int);
// init(*grid, 1);
// insert(*grid, 7, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE });
// free(*grid);
// assert(grid.count == 0);
// ```
free :: (grid: *$G/Grid) {
    push_allocator(grid.allocator);

    for *bucket: grid.cells array_reset(bucket);
    for *bucket: grid.spare array_reset(bucket);

    array_reset(*grid.spare);
    array_reset(*grid.large);
    Hash_Map.free(*grid.cells);
    Hash_Map.free(*grid.slots);
    array_reset(*grid.items);
    grid.count = 0;
}

// Takes every item out and keeps the memory for reuse: filling the grid again with no more items,
// in no more cells, than it held before allocates nothing.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(2, float32, int);
// init(*grid, 1);
// defer free(*grid);
// insert(*grid, 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE });
// clear(*grid);
// assert(grid.count == 0 && !contains(*grid, 1));
// ```
clear :: (grid: *$G/Grid) {
    push_allocator(grid.allocator);

    for *bucket: grid.cells keep_bucket(grid, bucket);

    Hash_Map.clear(*grid.cells);
    Hash_Map.clear(*grid.slots);
    array_reset_keeping_memory(*grid.large);
    array_reset_keeping_memory(*grid.items);
    grid.count = 0;
}

// ---- Items ----

// Adds the item `handle` with the box `box`. Returns false, and changes nothing, when `handle` is
// already in the grid (use [move] to change its box). The box must be finite; an empty box is kept
// but no query finds it.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(3, float32, int);
// init(*grid, 4);
// defer free(*grid);
// box := Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE };
// assert(insert(*grid, 42, box));
// assert(!insert(*grid, 42, box));
// assert(grid.count == 1);
// ```
insert :: (grid: *$G/Grid, handle: G.Handle, box: Aabb(G.N, G.T)) -> bool {
    push_allocator(grid.allocator);

    slot, added := Hash_Map.entry(*grid.slots, handle);
    if !added return false;

    slot.* = grid.items.count;

    item: Grid_Item(G.N, G.T, G.Handle);
    item.handle = handle;
    item.box = box;
    item.low, item.high = cell_range(grid.cell_size, box);
    array_add(*grid.items, item);
    grid.count = grid.items.count;

    link_cells(grid, grid.items.count - 1);

    return true;
}

// Takes the item out. Returns false when `handle` is not in the grid.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(3, float32, int);
// init(*grid, 4);
// defer free(*grid);
// insert(*grid, 1, Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE });
// assert(delete(*grid, 1) && !delete(*grid, 1) && grid.count == 0);
// ```
delete :: (grid: *$G/Grid, handle: G.Handle) -> bool {
    push_allocator(grid.allocator);

    index, found := Hash_Map.delete(*grid.slots, handle);
    if !found return false;

    unlink_cells(grid, index);
    last := grid.items.count - 1;

    if index != last {
        // The last item takes the freed place, in the item list and in its cells.
        relink_cells(grid, last, index);
        grid.items[index] = grid.items[last];
        slot := Hash_Map.find(*grid.slots, grid.items[index].handle);
        slot.* = index;
    }

    grid.items.count -= 1;
    grid.count = grid.items.count;

    return true;
}

// Gives the item a new box. Cells are only touched when the box moves into different cells, so
// small movements are cheap. Returns false when `handle` is not in the grid.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(3, float32, int);
// init(*grid, 4);
// defer free(*grid);
// insert(*grid, 1, Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE });
// assert(move(*grid, 1, Aabb3.{ min = Vec3.{ 50, 0, 0 }, max = Vec3.{ 51, 1, 1 } }));
// found: [..] int;
// defer array_free(found);
// query(*grid, Aabb3.{ min = Vec3.{ 49, 0, 0 }, max = Vec3.{ 52, 2, 2 } }, *found);
// assert(found.count == 1 && found[0] == 1);
// ```
move :: (grid: *$G/Grid, handle: G.Handle, box: Aabb(G.N, G.T)) -> bool {
    push_allocator(grid.allocator);

    slot := Hash_Map.find(*grid.slots, handle);
    if !slot return false;

    index := slot.*;
    low, high := cell_range(grid.cell_size, box);

    if low == grid.items[index].low && high == grid.items[index].high {
        grid.items[index].box = box;
        return true;
    }

    unlink_cells(grid, index);
    grid.items[index].box = box;
    grid.items[index].low = low;
    grid.items[index].high = high;
    link_cells(grid, index);

    return true;
}

// Whether the grid holds `handle`.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(2, float32, int);
// init(*grid, 1);
// defer free(*grid);
// insert(*grid, 5, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE });
// assert(contains(*grid, 5) && !contains(*grid, 6));
// ```
contains :: (grid: *$G/Grid, handle: G.Handle) -> bool {
    return Hash_Map.contains(*grid.slots, handle);
}

// The box stored for `handle`, and whether the grid holds it.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(2, float32, int);
// init(*grid, 1);
// defer free(*grid);
// box := Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE };
// insert(*grid, 5, box);
// found, ok := box_of(*grid, 5);
// assert(ok && found == box);
// ```
box_of :: (grid: *$G/Grid, handle: G.Handle) -> Aabb(G.N, G.T), bool {
    slot := Hash_Map.find(*grid.slots, handle);
    if !slot return .{}, false;
    return grid.items[slot.*].box, true;
}

// ---- Queries ----

// Adds to `results` the handle of every item whose box overlaps `shape`, each once, in no
// particular order. `shape` is an [Aabb], [Sphere], [Obb], [Capsule], [Segment] or [Triangle] (the
// ones [overlaps] takes with a box); the test against an item is `overlaps(shape, item box)`, so
// touching counts. `results` is an array you own and free; the grid only appends to it.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(2, float32, string);
// init(*grid, 10);
// defer free(*grid);
// insert(*grid, "tree", Aabb2.{ min = Vec2.{ 0, 0 }, max = Vec2.{ 2, 5 } });
// insert(*grid, "rock", Aabb2.{ min = Vec2.{ 30, 0 }, max = Vec2.{ 32, 2 } });
// found: [..] string;
// defer array_free(found);
// query(*grid, Aabb2.{ min = Vec2.{ 1, 1 }, max = Vec2.{ 3, 3 } }, *found);
// assert(found.count == 1 && found[0] == "tree");
// ```
query :: (grid: *$G/Grid, shape: $S, results: *[..] G.Handle) {
    area := bounds(shape);
    if is_empty(area) return;

    low, high := cell_range(grid.cell_size, area);

    if cell_total(low, high) > grid.items.count {
        // A big query over a sparse grid: testing every item beats visiting every cell.
        for grid.items {
            if overlaps(shape, it.box) array_add(results, it.handle);
        }

        return;
    }

    for k: 0..cell_total(low, high) - 1 {
        cell := cell_at(low, high, k);
        bucket := Hash_Map.find(*grid.cells, cell_key(cell));

        if !bucket continue;

        for index: bucket.* {
            item := *grid.items[index];

            // An item sits in the buckets of all its cells, and hashed cells can share a
            // bucket: report it only from the first cell it shares with the query.
            if !cell_in_range(cell, item.low, item.high) continue;
            if cell != max(item.low, low) continue;
            if overlaps(shape, item.box) array_add(results, item.handle);
        }
    }

    for grid.large {
        item := *grid.items[it];

        if overlaps(shape, item.box) array_add(results, item.handle);
    }
}

// Adds to `results` the handle of every item whose box touches the ball of the given center and
// radius. The same as `query(grid, Sphere.{ center, radius }, results)`.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(3, float32, int);
// init(*grid, 5);
// defer free(*grid);
// insert(*grid, 1, Aabb3.{ min = Vec3.{ 3, 0, 0 }, max = Vec3.{ 4, 1, 1 } });
// insert(*grid, 2, Aabb3.{ min = Vec3.{ 9, 0, 0 }, max = Vec3.{ 10, 1, 1 } });
// found: [..] int;
// defer array_free(found);
// query_radius(*grid, Vec3.ZERO, 5, *found);
// assert(found.count == 1 && found[0] == 1);
// ```
query_radius :: (grid: *$G/Grid, center: Vec(G.N, G.T), radius: G.T, results: *[..] G.Handle) {
    query(grid, Sphere(G.N, G.T).{ center, radius }, results);
}

#scope_module

// The first and last cell (inclusive) a box touches.
cell_range :: (cell_size: $T, box: Aabb($N, T)) -> Vec(N, s32), Vec(N, s32) {
    low: Vec(N, s32);
    high: Vec(N, s32);

    for i: 0..N - 1 {
        low.e[i] = cell_coordinate(box.min.e[i], cell_size);
        high.e[i] = cell_coordinate(box.max.e[i], cell_size);
    }

    return low, high;
}

// An item over more cells than this goes in `grid.large` instead of into each cell.
MAX_ITEM_CELLS :: 4096;

// The cell holding coordinate `x`, kept within about a billion cells of the origin.
cell_coordinate :: inline (x: $T, cell_size: T) -> s32 {
    cell := Math.floor(x / cell_size);
    return cast(s32) smax(smin(cell, cast(T) 1.0e9), cast(T) -1.0e9);
}

// How many cells the range holds; 0 when it is inverted (an empty box).
cell_total :: (low: Vec($N, s32), high: Vec(N, s32)) -> s64 {
    total: s64 = 1;

    for i: 0..N - 1 {
        if high.e[i] < low.e[i] return 0;
        extent := cast(s64) high.e[i] - cast(s64) low.e[i] + 1;

        // Three axes of `s32` cells can pass the range of `s64`: hold at its largest value.
        total = ifx total > Math.S64_MAX / extent then Math.S64_MAX else total * extent;
    }

    return total;
}

// The cell number `k` of the range, counting along x first.
cell_at :: (low: Vec($N, s32), high: Vec(N, s32), k: s64) -> Vec(N, s32) {
    cell: Vec(N, s32);
    rest := k;

    for i: 0..N - 1 {
        extent := cast(s64) high.e[i] - cast(s64) low.e[i] + 1;
        cell.e[i] = cast(s32) (cast(s64) low.e[i] + rest % extent);
        rest /= extent;
    }

    return cell;
}

cell_in_range :: (cell: Vec($N, s32), low: Vec(N, s32), high: Vec(N, s32)) -> bool {
    for i: 0..N - 1 {
        if cell.e[i] < low.e[i] || cell.e[i] > high.e[i] return false;
    }

    return true;
}

// The hash-map key of a cell: distinct cells may share a key, which the queries allow for.
cell_key :: (cell: Vec($N, s32)) -> u64 {
    h: u64 = 0xcbf29ce484222325;

    for i: 0..N - 1 {
        h ^= cast(u64) (cast,no_check(u32) cell.e[i]);
        h *= 0x100000001b3;
        h ^= h >> 29;
    }

    return h ^ (h >> 32);
}

// Adds item `index` to the bucket of each of its cells.
link_cells :: (grid: *$G/Grid, index: int) {
    item := grid.items[index];
    total := cell_total(item.low, item.high);

    if total > MAX_ITEM_CELLS {
        array_add(*grid.large, cast(s32) index);
        return;
    }

    for k: 0..total - 1 {
        bucket, added := Hash_Map.entry(*grid.cells, cell_key(cell_at(item.low, item.high, k)));

        if added && grid.spare.count > 0 {
            bucket.* = grid.spare[grid.spare.count - 1];
            grid.spare.count -= 1;
        }

        array_add(bucket, cast(s32) index);
    }
}

// Empties a cell's list and keeps its memory in `spare` for the next cell that needs one.
keep_bucket :: (grid: *$G/Grid, bucket: *[..] s32) {
    bucket.count = 0;
    array_add(*grid.spare, bucket.*);
    bucket.* = ([..] s32).{};
}

// Takes item `index` out of the bucket of each of its cells, dropping buckets that empty.
unlink_cells :: (grid: *$G/Grid, index: int) {
    item := grid.items[index];
    total := cell_total(item.low, item.high);

    if total > MAX_ITEM_CELLS {
        for grid.large {
            if it == index {
                grid.large[it_index] = grid.large[grid.large.count - 1];
                grid.large.count -= 1;
                break;
            }
        }

        return;
    }

    for k: 0..total - 1 {
        key := cell_key(cell_at(item.low, item.high, k));
        bucket := Hash_Map.find(*grid.cells, key);

        if !bucket continue;

        for entry: bucket.* {
            if entry == index {
                bucket.*[it_index] = bucket.*[bucket.count - 1];
                bucket.count -= 1;
                break;
            }
        }

        if bucket.count == 0 {
            keep_bucket(grid, bucket);
            Hash_Map.delete(*grid.cells, key);
        }
    }
}

// Renames item `from` to `to` in the bucket of each of its cells.
relink_cells :: (grid: *$G/Grid, from: int, to: int) {
    item := grid.items[from];
    total := cell_total(item.low, item.high);

    if total > MAX_ITEM_CELLS {
        for grid.large {
            if it == from {
                grid.large[it_index] = cast(s32) to;
                break;
            }
        }

        return;
    }

    for k: 0..total - 1 {
        bucket := Hash_Map.find(*grid.cells, cell_key(cell_at(item.low, item.high, k)));
        if !bucket continue;

        for entry: bucket.* {
            if entry == from {
                bucket.*[it_index] = cast(s32) to;
                break;
            }
        }
    }
}
