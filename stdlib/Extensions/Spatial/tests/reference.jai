// Compares the grid and the tree with answers computed in Python, in exact fractions, by
// tools/stdlib_conformance/spatial.py (which `jacket test` runs into the output directory): area,
// ball, segment and triangle queries, nearest hits along rays by the slab method (Kay and Kajiya,
// "Ray tracing complex scenes", 1986) with the ties and the distance limits, view frustums, and the
// answers after every step of random insert, delete and move sequences. The scenes are in 2D and 3D
// and have mixed, degenerate and empty boxes, boxes on cell boundaries, far and negative
// coordinates and identical boxes; each is queried through every grid cell size and tree layout.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";
#import "Math";
Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

#insert #run Env_Output_File.read_entire_file(Env_Output.output_path("spatial-conformance/expected.jai"));

// ---- Converting the rows ----

handle_of :: (item: int) -> int {
    return item * 37 + 5;
}

item_of :: (handle: int) -> int {
    return (handle - 5) / 37;
}

vec_of :: ($N: int, a: [3] float64) -> Vec(N, float32) {
    v: Vec(N, float32);
    for i: 0..N - 1 v.e[i] = cast(float32) a[i];
    return v;
}

box_of_row :: ($N: int, low: [3] float64, high: [3] float64) -> Aabb(N, float32) {
    return .{ vec_of(N, low), vec_of(N, high) };
}

// The item numbers in `found` as a bit set, and whether each came once.
mask_of :: (found: [] int) -> u64, bool {
    result: u64;
    once := true;

    for found {
        bit: u64 = cast(u64) 1 << cast(u64) item_of(it);
        if result & bit once = false;
        result |= bit;
    }

    return result, once;
}

describe :: (scene_index: int, what: string, found: u64, wanted: u64) -> string {
    return tprint("scene % (%): % found %x wanted %x", scene_index, FLAVOR_NAMES[SCENES[scene_index].flavor], what, found, wanted);
}

FLAVOR_NAMES :: string.["mixed", "degenerate", "lattice", "negative", "identical", "spread", "view"];

// ---- What a layout is ----

// How a tree comes to hold the items of a scene.
Layout :: enum {
    BUILT;
    BUILT_MEDIAN;
    BUILT_TWO_BINS;
    BUILT_MANY_BINS;
    BUILT_ONE_BIN;
    BUILT_TOO_MANY_BINS;
    BUILT_NEGATIVE_BINS;
    INSERTED;
    INSERTED_REVERSED;
    INSERTED_SHUFFLED;
    REBUILT;
    MOVED_AWAY_AND_BACK;
    DELETED_AND_INSERTED_AGAIN;
}

scene_items :: ($N: int, scene: Scene_Row) -> [..] Bvh_Item(N, float32, int) {
    items: [..] Bvh_Item(N, float32, int);

    for i: 0..scene.item_count - 1 {
        row := ITEMS[scene.items + i];
        array_add(*items, .{ handle_of(i), box_of_row(N, row.low, row.high) });
    }

    return items;
}

shuffle :: (order: [] int, seed: u64) {
    rng := rng_seeded(seed);

    for i: 0..order.count - 2 {
        j := i + cast(int) rng_below(*rng, cast(u64) (order.count - i));
        t := order[i];
        order[i] = order[j];
        order[j] = t;
    }
}

fill_tree :: (bvh: *Bvh($N, float32, int), scene: Scene_Row, scene_index: int, layout: Layout) {
    items := scene_items(N, scene);

    defer array_free(items);

    order: [..] int;

    defer array_free(order);
    for items array_add(*order, it_index);

    if layout == .BUILT || layout == .REBUILT || layout == .MOVED_AWAY_AND_BACK || layout == .DELETED_AND_INSERTED_AGAIN {
        build(bvh, items);
    } else if layout == .BUILT_MEDIAN {
        build(bvh, items, .{ bins = 0 });
    } else if layout == .BUILT_TWO_BINS {
        build(bvh, items, .{ bins = 2 });
    } else if layout == .BUILT_MANY_BINS {
        build(bvh, items, .{ bins = 64 });
    } else if layout == .BUILT_ONE_BIN {
        build(bvh, items, .{ bins = 1 });
    } else if layout == .BUILT_TOO_MANY_BINS {
        build(bvh, items, .{ bins = 1000 });
    } else if layout == .BUILT_NEGATIVE_BINS {
        build(bvh, items, .{ bins = -3 });
    } else {
        if layout == .INSERTED_REVERSED {
            for 0..order.count - 1 order[it] = order.count - 1 - it;
        } else if layout == .INSERTED_SHUFFLED {
            shuffle(order, cast(u64) scene_index + 1);
        }

        for order expect(insert(bvh, items[it].handle, items[it].box), "insert");
    }

    if layout == .REBUILT {
        rebuild(bvh);
    } else if layout == .MOVED_AWAY_AND_BACK {
        // Every item to a far place and back: each box must be refit all the way up.
        for items expect(move(bvh, it.handle, box_of_row(N, .[1000.0 + it_index, 1000, 1000], .[1001.0 + it_index, 1001, 1001])), "move away");
        for items expect(move(bvh, it.handle, it.box), "move back");
    } else if layout == .DELETED_AND_INSERTED_AGAIN {
        for 0..items.count - 1 {
            if it % 2 == 0 expect(delete(bvh, items[it].handle), "delete");
        }

        expect(bvh.items.count == items.count / 2, "half are left");

        for 0..items.count - 1 {
            if it % 2 == 0 expect(insert(bvh, items[it].handle, items[it].box), "insert again");
        }
    }

    expect(bvh.items.count == items.count, "count");
}

// ---- Queries ----

check_queries :: (s: *$S, $N: int, scene: Scene_Row, scene_index: int, label: string) {
    found: [..] int;

    defer array_free(found);

    for i: 0..scene.area_count - 1 {
        row := AREAS[scene.areas + i];

        found.count = 0;
        query(s, box_of_row(N, row.low, row.high), *found);
        got, once := mask_of(found);

        expect(got == row.hits && once, tprint("% %", label, describe(scene_index, tprint("area %", i), got, row.hits)));
    }

    for i: 0..scene.sphere_count - 1 {
        row := SPHERES[scene.spheres + i];
        wanted := row.hits;

        found.count = 0;
        query_radius(s, vec_of(N, row.center), cast(float32) row.radius, *found);
        got, once := mask_of(found);

        expect(got == wanted && once, tprint("% %", label, describe(scene_index, tprint("radius %", i), got, wanted)));

        found.count = 0;
        query(s, Sphere(N, float32).{ vec_of(N, row.center), cast(float32) row.radius }, *found);
        got, once = mask_of(found);
        expect(got == wanted && once, tprint("% %", label, describe(scene_index, tprint("sphere %", i), got, wanted)));
    }

    for i: 0..scene.segment_count - 1 {
        row := SEGMENTS[scene.segments + i];

        found.count = 0;
        query(s, Segment(N, float32).{ vec_of(N, row.a), vec_of(N, row.b) }, *found);
        got, once := mask_of(found);

        expect(got == row.hits && once, tprint("% %", label, describe(scene_index, tprint("segment %", i), got, row.hits)));
    }

    #if N == 3 {
        for i: 0..scene.triangle_count - 1 {
            row := TRIANGLES[scene.triangles + i];

            found.count = 0;
            query(s, Triangle3.{ vec_of(3, row.a), vec_of(3, row.b), vec_of(3, row.c) }, *found);
            got, once := mask_of(found);

            expect(got == row.hits && once, tprint("% %", label, describe(scene_index, tprint("triangle %", i), got, row.hits)));
        }
    }
}

// ---- Rays ----

Exact_Data :: struct {
    first: int;
    calls: int;
    last_limit: float32;
    // A call whose limit grew, or whose box the ray misses within the limit.
    bad: int;
}

// Each item is its box shrunk by a quarter on each side, to its middle where it is narrower than half.
shrunk_box :: ($N: int, row: Box_Row) -> Aabb(N, float32) {
    box: Aabb(N, float32);

    for i: 0..N - 1 {
        low := cast(float32) row.low[i];
        high := cast(float32) row.high[i];
        s := min(0.25, (high - low) / 2);

        box.min.e[i] = low + s;
        box.max.e[i] = high - s;
    }

    return box;
}

exact_shape :: ($N: int, handle: int, ray: Ray(N, float32), limit: float32, data: *void) -> float32, bool {
    d := cast(*Exact_Data) data;
    row := ITEMS[d.first + item_of(handle)];

    // The tree only offers items whose boxes the ray meets before the limit, and the limit only shrinks.
    if d.calls > 0 && limit > d.last_limit d.bad += 1;

    d.calls += 1;
    d.last_limit = limit;

    whole, whole_hit := raycast(ray, box_of_row(N, row.low, row.high));
    if !whole_hit || whole.distance > limit d.bad += 1;

    hit, ok := raycast(ray, shrunk_box(N, row), limit);

    return hit.distance, ok;
}

exact_shape_2d :: (handle: int, ray: Ray2, limit: float32, data: *void) -> float32, bool {
    return exact_shape(2, handle, ray, limit, data);
}

exact_shape_3d :: (handle: int, ray: Ray3, limit: float32, data: *void) -> float32, bool {
    return exact_shape(3, handle, ray, limit, data);
}

near :: (a: float32, b: float64) -> bool {
    return abs(cast(float64) a - b) <= 1.0e-5 * max(1.0, abs(b));
}

check_rays :: (bvh: *Bvh($N, float32, int), scene: Scene_Row, scene_index: int, label: string) {
    for i: 0..scene.ray_count - 1 {
        row := RAYS[scene.rays + i];
        ray := Ray(N, float32).{ vec_of(N, row.origin), vec_of(N, row.direction) };
        limit := ifx row.limit < 0 then FLOAT32_INFINITY else cast(float32) row.limit;
        at := tprint("% scene % (%) ray % limit %", label, scene_index, FLAVOR_NAMES[scene.flavor], i, row.limit);

        handle, distance, found := raycast_boxes(bvh, ray, limit);

        expect(found == row.found, tprint("%: found % wanted %", at, found, row.found));

        if found && row.found {
            expect(near(distance, row.distance), tprint("%: distance % wanted %", at, distance, row.distance));
            expect((row.tied >> cast(u64) item_of(handle)) & 1 == 1, tprint("%: item % is not among the nearest %x", at, item_of(handle), row.tied));
        }

        data := Exact_Data.{ first = scene.items };

        #if N == 2 {
            handle, distance, found = raycast(bvh, ray, exact_shape_2d, *data, limit);
        } else {
            handle, distance, found = raycast(bvh, ray, exact_shape_3d, *data, limit);
        }

        expect(found == row.exact_found, tprint("%: exact found % wanted %", at, found, row.exact_found));

        if found && row.exact_found {
            expect(near(distance, row.exact_distance), tprint("%: exact distance % wanted %", at, distance, row.exact_distance));
            expect((row.exact_tied >> cast(u64) item_of(handle)) & 1 == 1, tprint("%: exact item % is not among the nearest %x", at, item_of(handle), row.exact_tied));
        }

        expect(data.bad == 0, tprint("%: % callbacks got a limit that grew or a box the ray misses", at, data.bad));
    }
}

check_frustums :: (bvh: *Bvh(3, float32, int), scene: Scene_Row, scene_index: int, label: string) {
    found: [..] int;

    defer array_free(found);

    for i: 0..scene.frustum_count - 1 {
        row := FRUSTUMS[scene.frustums + i];
        m: Mat4;

        for r: 0..3 for c : 0..3 m.e[c * 4 + r] = cast(float32) row.matrix[r * 4 + c];

        found.count = 0;
        query_frustum(bvh, frustum_zo(Frustum, m), *found);
        got, once := mask_of(found);
        undecided := ~row.ties;

        // Exactly the boxes the six planes keep; those are all the boxes the volume truly meets.
        expect((got & undecided) == (row.maybe & undecided) && once, tprint("% %", label, describe(scene_index, tprint("frustum %", i), got & undecided, row.maybe & undecided)));
        expect((row.exact & undecided & ~got) == 0, tprint("% frustum %: a box inside the view was dropped", label, i));
    }
}

check_scene_on_tree :: ($N: int, scene: Scene_Row, scene_index: int, layout: Layout) {
    bvh: Bvh(N, float32, int);

    defer deinit(*bvh);
    fill_tree(*bvh, scene, scene_index, layout);

    label := tprint("%", layout);

    check_queries(*bvh, N, scene, scene_index, label);
    check_rays(*bvh, scene, scene_index, label);

    #if N == 3 check_frustums(*bvh, scene, scene_index, label);
}

check_scene_on_grid :: ($N: int, scene: Scene_Row, scene_index: int, cell: float32, shuffled: bool) {
    grid: Grid(N, float32, int);

    init(*grid, cell);
    defer deinit(*grid);

    order: [..] int;

    defer array_free(order);
    for 0..scene.item_count - 1 array_add(*order, it);
    if shuffled shuffle(order, cast(u64) scene_index + 77);

    for order {
        row := ITEMS[scene.items + it];
        expect(insert(*grid, handle_of(it), box_of_row(N, row.low, row.high)), "insert");
    }

    expect(grid.count == scene.item_count, "count");
    check_queries(*grid, N, scene, scene_index, tprint("grid cell %", cell));
}

check_every_scene_on_tree :: (layout: Layout) {
    for scene, scene_index: SCENES {
        if scene.dims == 2 check_scene_on_tree(2, scene, scene_index, layout);
        else check_scene_on_tree(3, scene, scene_index, layout);
    }
}

check_every_scene_on_grid :: (cell: float32, shuffled: bool) {
    for scene, scene_index: SCENES {
        if scene.dims == 2 check_scene_on_grid(2, scene, scene_index, cell, shuffled);
        else check_scene_on_grid(3, scene, scene_index, cell, shuffled);
    }
}

// ---- Grids ----

a_grid_with_cells_of_half_a_unit_matches_the_exact_answers :: () {
    check_every_scene_on_grid(0.5, false);
} @test

a_grid_with_cells_of_three_quarters_matches_the_exact_answers :: () {
    check_every_scene_on_grid(0.75, false);
} @test

a_grid_with_unit_cells_matches_the_exact_answers :: () {
    check_every_scene_on_grid(1, false);
} @test

a_grid_with_cells_of_three_matches_the_exact_answers :: () {
    check_every_scene_on_grid(3, false);
} @test

a_grid_with_cells_of_eight_matches_the_exact_answers :: () {
    check_every_scene_on_grid(8, true);
} @test

a_grid_with_one_huge_cell_matches_the_exact_answers :: () {
    check_every_scene_on_grid(10000, false);
} @test

a_grid_filled_in_another_order_gives_the_same_answers :: () {
    check_every_scene_on_grid(2, true);
} @test

// ---- Trees ----

a_tree_built_with_the_surface_area_heuristic_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.BUILT);
} @test

a_tree_built_at_the_median_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.BUILT_MEDIAN);
} @test

a_tree_built_with_two_bins_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.BUILT_TWO_BINS);
} @test

a_tree_built_with_many_bins_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.BUILT_MANY_BINS);
} @test

a_tree_built_with_one_bin_matches_the_exact_answers :: () {
    // Fewer than two bins is the median split.
    check_every_scene_on_tree(.BUILT_ONE_BIN);
} @test

a_tree_built_with_more_bins_than_allowed_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.BUILT_TOO_MANY_BINS);
} @test

a_tree_built_with_negative_bins_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.BUILT_NEGATIVE_BINS);
} @test

a_tree_grown_by_inserts_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.INSERTED);
} @test

a_tree_grown_by_inserts_in_reverse_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.INSERTED_REVERSED);
} @test

a_tree_grown_by_inserts_in_a_shuffled_order_matches_the_exact_answers :: () {
    check_every_scene_on_tree(.INSERTED_SHUFFLED);
} @test

a_rebuilt_tree_keeps_the_exact_answers :: () {
    check_every_scene_on_tree(.REBUILT);
} @test

a_tree_whose_items_all_moved_away_and_back_keeps_the_exact_answers :: () {
    check_every_scene_on_tree(.MOVED_AWAY_AND_BACK);
} @test

a_tree_with_half_its_items_deleted_and_inserted_again_keeps_the_exact_answers :: () {
    check_every_scene_on_tree(.DELETED_AND_INSERTED_AGAIN);
} @test

// ---- Edit sequences ----

// Applies the steps of one sequence to a grid or a tree and checks the answers after each.
check_edits :: (s: *$S, $N: int, edit: Edit_Row, edit_index: int, label: string, rebuild_every: int) {
    found: [..] int;

    defer array_free(found);

    probe := box_of_row(N, edit.probe_low, edit.probe_high);
    center := vec_of(N, edit.center);
    ray := Ray(N, float32).{ vec_of(N, edit.ray_origin), vec_of(N, edit.ray_direction) };

    for step: 0..edit.op_count - 1 {
        op := OPS[edit.ops + step];
        box := box_of_row(N, op.low, op.high);
        at := tprint("% edit % step % (kind %, item %)", label, edit_index, step, op.kind, op.handle);
        ok: bool;

        if op.kind == 0 {
            ok = insert(s, handle_of(op.handle), box);
        } else if op.kind == 1 {
            ok = delete(s, handle_of(op.handle));
        } else {
            ok = move(s, handle_of(op.handle), box);
        }

        expect(ok == op.ok, tprint("%: returned % wanted %", at, ok, op.ok));

        count: int;

        #if S == Bvh(N, float32, int) {
            if rebuild_every > 0 && step % rebuild_every == rebuild_every - 1 rebuild(s);
            count = s.items.count;
        } else {
            count = s.count;
        }

        expect(count == op.count, tprint("%: % items wanted %", at, count, op.count));
        listed := op.kind == 0 || (op.kind == 2 && op.ok);

        expect(contains(s, handle_of(op.handle)) == listed, tprint("%: contains wanted %", at, listed));

        found.count = 0;
        query(s, probe, *found);
        got, once := mask_of(found);

        expect(got == op.box_hits && once, tprint("%: box %x wanted %x", at, got, op.box_hits));

        found.count = 0;
        query_radius(s, center, cast(float32) edit.radius, *found);
        got, once = mask_of(found);
        expect(got == op.ball_hits && once, tprint("%: ball %x wanted %x", at, got, op.ball_hits));

        #if S == Bvh(N, float32, int) {
            handle, distance, hit := raycast_boxes(s, ray);

            expect(hit == op.ray_found, tprint("%: ray found % wanted %", at, hit, op.ray_found));

            if hit && op.ray_found {
                expect(near(distance, op.ray_distance), tprint("%: ray distance % wanted %", at, distance, op.ray_distance));
                expect((op.ray_tied >> cast(u64) item_of(handle)) & 1 == 1, tprint("%: ray item % not among %x", at, item_of(handle), op.ray_tied));
            }
        }
    }
}

check_edits_on_grid :: ($N: int, edit: Edit_Row, edit_index: int, cell: float32) {
    grid: Grid(N, float32, int);

    init(*grid, cell);
    defer deinit(*grid);

    for i: 0..edit.item_count - 1 {
        row := ITEMS[edit.items + i];
        insert(*grid, handle_of(i), box_of_row(N, row.low, row.high));
    }

    check_edits(*grid, N, edit, edit_index, tprint("grid cell %", cell), 0);
}

check_edits_on_tree :: ($N: int, edit: Edit_Row, edit_index: int, built: bool, rebuild_every: int) {
    bvh: Bvh(N, float32, int);

    defer deinit(*bvh);

    scene := Scene_Row.{ dims = N, items = edit.items, item_count = edit.item_count };
    items := scene_items(N, scene);

    defer array_free(items);

    if built {
        build(*bvh, items);
    } else {
        for items insert(*bvh, it.handle, it.box);
    }

    check_edits(*bvh, N, edit, edit_index, tprint("tree built % rebuilt every %", built, rebuild_every), rebuild_every);
}

grids_follow_every_insert_delete_and_move_exactly :: () {
    for cell: float32.[0.5, 3, 8, 10000] {
        for edit, edit_index: EDITS {
            if edit.dims == 2 check_edits_on_grid(2, edit, edit_index, cell);
            else check_edits_on_grid(3, edit, edit_index, cell);
        }
    }
} @test

trees_follow_every_insert_delete_and_move_exactly :: () {
    for edit, edit_index: EDITS {
        if edit.dims == 2 {
            check_edits_on_tree(2, edit, edit_index, true, 0);
            check_edits_on_tree(2, edit, edit_index, false, 0);
        } else {
            check_edits_on_tree(3, edit, edit_index, true, 0);
            check_edits_on_tree(3, edit, edit_index, false, 0);
        }
    }
} @test

trees_keep_the_exact_answers_when_rebuilt_during_the_edits :: () {
    for edit, edit_index: EDITS {
        if edit.dims == 2 {
            check_edits_on_tree(2, edit, edit_index, true, 7);
            check_edits_on_tree(2, edit, edit_index, false, 1);
        } else {
            check_edits_on_tree(3, edit, edit_index, true, 7);
            check_edits_on_tree(3, edit, edit_index, false, 1);
        }
    }
} @test
