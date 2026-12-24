// Documented edge cases of the grid and the tree.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";

unit_box :: (x: float32, y: float32, z: float32) -> Aabb3 {
    return .{ Vec3.{ x, y, z }, Vec3.{ x + 1, y + 1, z + 1 } };
}

inserting_a_handle_twice_is_refused_and_keeps_the_first_box :: () {
    grid: Grid(3, float32, int);

    init(*grid, 4);
    defer free(*grid);

    expect(insert(*grid, 1, unit_box(0, 0, 0)), "first insert");
    expect(!insert(*grid, 1, unit_box(50, 50, 50)), "second insert");
    box, ok := box_of(*grid, 1);

    expect(ok && box == unit_box(0, 0, 0), "the first box is kept");
    expect(grid.count == 1, "count");
} @test

deleting_or_moving_a_missing_handle_reports_false :: () {
    grid: Grid(3, float32, int);

    init(*grid, 4);
    defer free(*grid);

    expect(!delete(*grid, 9), "delete");
    expect(!move(*grid, 9, unit_box(0, 0, 0)), "move");
    expect(!contains(*grid, 9), "contains");
    _, ok := box_of(*grid, 9);

    expect(!ok, "box_of");
} @test

an_empty_query_box_finds_nothing :: () {
    grid: Grid(3, float32, int);

    init(*grid, 4);
    defer free(*grid);
    insert(*grid, 1, unit_box(0, 0, 0));

    found: [..] int;

    defer array_free(found);
    query(*grid, Aabb3.{}, *found);
    expect(found.count == 0, tprint("found %", found.count));
} @test

touching_boxes_are_found :: () {
    grid: Grid(3, float32, int);

    init(*grid, 4);
    defer free(*grid);
    insert(*grid, 1, unit_box(0, 0, 0));

    found: [..] int;

    defer array_free(found);
    query(*grid, unit_box(1, 0, 0), *found);
    expect(found.count == 1, "shared face");
} @test

an_item_on_a_cell_boundary_is_reported_once :: () {
    grid: Grid(3, float32, int);

    init(*grid, 1);
    defer free(*grid);
    insert(*grid, 1, .{ Vec3.{ -2, -2, -2 }, Vec3.{ 3, 3, 3 } });

    found: [..] int;

    defer array_free(found);
    query(*grid, Aabb3.{ Vec3.{ -5, -5, -5 }, Vec3.{ 5, 5, 5 } }, *found);
    expect(found.count == 1, tprint("found % times", found.count));
} @test

a_cleared_grid_is_empty_and_reusable :: () {
    grid: Grid(2, float32, int);

    init(*grid, 2);
    defer free(*grid);
    insert(*grid, 1, Aabb2.{ Vec2.ZERO, Vec2.ONE });
    clear(*grid);
    expect(grid.count == 0 && !contains(*grid, 1), "cleared");

    expect(insert(*grid, 1, Aabb2.{ Vec2.ZERO, Vec2.ONE }), "inserted again");
    found: [..] int;

    defer array_free(found);
    query_radius(*grid, Vec2.ZERO, 1, *found);
    expect(found.count == 1, "found");
} @test

a_tree_over_no_items_answers_nothing :: () {
    bvh: Bvh(3, float32, int);

    build(*bvh, Bvh_Item(3, float32, int).[]);
    defer free(*bvh);

    found: [..] int;

    defer array_free(found);
    query(*bvh, unit_box(0, 0, 0), *found);
    expect(found.count == 0, "query");

    _, _, hit := raycast_boxes(*bvh, Ray3.{ Vec3.ZERO, Vec3.Z });

    expect(!hit, "ray");
    rebuild(*bvh);
} @test

a_tree_over_one_item_and_identical_boxes_works :: () {
    bvh: Bvh(3, float32, int);
    items: [20] Bvh_Item(3, float32, int);

    for *items it.* = .{ it_index, unit_box(1, 1, 1) };

    build(*bvh, items);
    defer free(*bvh);

    found: [..] int;

    defer array_free(found);
    query(*bvh, unit_box(1, 1, 1), *found);
    expect(found.count == 20, tprint("found %", found.count));
} @test

a_tree_without_bins_splits_at_the_median :: () {
    bvh: Bvh(2, float32, int);
    items: [50] Bvh_Item(2, float32, int);

    for *items {
        x := cast(float32) it_index;
        it.* = .{ it_index, Aabb2.{ Vec2.{ x, 0 }, Vec2.{ x + 0.5, 1 } } };
    }

    build(*bvh, items, .{ bins = 0 });
    defer free(*bvh);

    found: [..] int;

    defer array_free(found);
    query(*bvh, Aabb2.{ Vec2.{ 10, 0 }, Vec2.{ 12.2, 1 } }, *found);
    expect(found.count == 3, tprint("found %", found.count));
} @test

moving_a_missing_handle_in_a_tree_reports_false :: () {
    bvh: Bvh(2, float32, int);

    build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ Vec2.ZERO, Vec2.ONE } }]);
    defer free(*bvh);
    expect(!move(*bvh, 2, Aabb2.{ Vec2.ZERO, Vec2.ONE }), "move");
    expect(contains(*bvh, 1) && !contains(*bvh, 2), "contains");
} @test

a_ray_starting_inside_a_box_hits_it_at_distance_zero :: () {
    bvh: Bvh(3, float32, int);

    build(*bvh, Bvh_Item(3, float32, int).[.{ 4, .{ Vec3.{ -1, -1, -1 }, Vec3.{ 1, 1, 1 } } }]);
    defer free(*bvh);

    handle, distance, found := raycast_boxes(*bvh, Ray3.{ Vec3.ZERO, Vec3.X });

    expect(found && handle == 4 && distance == 0, tprint("% % %", found, handle, distance));
} @test

a_callback_that_rejects_every_item_finds_nothing :: () {
    reject :: (handle: int, ray: Ray3, limit: float32, data: *void) -> float32, bool {
        return 0, false;
    }

    bvh: Bvh(3, float32, int);

    build(*bvh, Bvh_Item(3, float32, int).[.{ 4, unit_box(0, 0, 0) }]);
    defer free(*bvh);

    _, _, found := raycast(*bvh, Ray3.{ Vec3.{ -5, 0.5, 0.5 }, Vec3.X }, reject);

    expect(!found, "found");
} @test

a_box_covering_more_cells_than_an_int_holds_is_still_searched :: () {
    grid: Grid(3, float32, int);

    init(*grid, 1);
    defer free(*grid);
    for 0..9 insert(*grid, it, unit_box(cast(float32) (it * 100), 0, 0));

    found: [..] int;

    defer array_free(found);

    for half: float32.[3.0e6, 1.0e9, 1.0e30] {
        found.count = 0;
        query(*grid, Aabb3.{ Vec3.{ -half, -half, -half }, Vec3.{ half, half, half } }, *found);
        expect(found.count == 10, tprint("a box of half size % found %", half, found.count));
    }
} @test

an_item_larger_than_the_world_is_stored_moved_and_deleted :: () {
    grid: Grid(3, float32, int);

    init(*grid, 1);
    defer free(*grid);
    huge := Aabb3.{ Vec3.{ -3.0e6, -3.0e6, -3.0e6 }, Vec3.{ 3.0e6, 3.0e6, 3.0e6 } };
    wide := Aabb3.{ Vec3.{ -1.0e4, -1.0e4, -1.0e4 }, Vec3.{ 1.0e4, 1.0e4, 1.0e4 } };

    insert(*grid, 1000, huge);
    for 0..49 insert(*grid, it, unit_box(cast(float32) (it * 100), 0, 0));

    insert(*grid, 1001, wide);

    found: [..] int;

    defer array_free(found);

    query_radius(*grid, Vec3.{ 50.5, 50.5, 0.5 }, 0.25, *found);
    expect(found.count == 2 && array_find(found, 1000) && array_find(found, 1001), tprint("%", found));

    // Deleting an earlier item renumbers the last one, which is one of the large ones.
    expect(delete(*grid, 0), "delete a small item");
    expect(move(*grid, 1000, unit_box(-50, -50, -50)), "the huge item shrinks");
    found.count = 0;
    query_radius(*grid, Vec3.{ 50.5, 50.5, 0.5 }, 0.25, *found);
    expect(found.count == 1 && found[0] == 1001, tprint("%", found));

    expect(move(*grid, 1000, huge), "and grows again");
    expect(delete(*grid, 1001), "delete a large item");
    found.count = 0;
    query_radius(*grid, Vec3.{ 50.5, 50.5, 0.5 }, 0.25, *found);
    expect(found.count == 1 && found[0] == 1000, tprint("%", found));
} @test

an_item_with_an_empty_box_is_in_no_view_volume :: () {
    items: [3] Bvh_Item(3, float32, int);
    items[0] = .{ 0, unit_box(0, 0, 0) };
    items[1] = .{ 1, .{} };
    items[2] = .{ 2, unit_box(1, 0, 0) };

    bvh: Bvh(3, float32, int);

    build(*bvh, items);
    defer free(*bvh);

    found: [..] int;

    defer array_free(found);

    // The whole tree lies inside, so no node below the root is classified.
    query_frustum(*bvh, frustum_zo(Frustum, orthographic_rh_zo(Mat4, -100, 100, -100, 100, -100, 100)), *found);
    expect(found.count == 2 && !array_find(found, 1), tprint("%", found));
} @test

// The arguments may point into the tree's own item list, which the call frees or grows.
// Scribbles over freed blocks, so reading one afterwards shows.
poisoning :: (mode: Allocator_Mode, size: s64, old_size: s64, old: *void, data: *void) -> *void {
    if mode == .FREE memset(old, 0xCD, old_size);
    return context.default_allocator.proc(mode, size, old_size, old, context.default_allocator.data);
}

a_tree_is_built_and_grown_from_its_own_items :: () {
    bvh: Bvh(3, float32, int);
    poisoned := Allocator.{ poisoning, null };
    items: [100] Bvh_Item(3, float32, int);

    for 0..99 items[it] = .{ it, unit_box(cast(float32) (it * 2), 0, 0) };

    build(*bvh, items, allocator = poisoned);
    defer free(*bvh);

    build(*bvh, bvh.items, allocator = poisoned);
    expect(bvh.items.count == 100, tprint("%", bvh.items.count));
    build(*bvh, array_view(bvh.items, 0, 50), allocator = poisoned);
    expect(bvh.items.count == 50, tprint("%", bvh.items.count));

    for bvh.items expect(it.box == unit_box(cast(float32) (it.handle * 2), 0, 0), tprint("item %", it.handle));

    seen := unit_box(0, 0, 0);

    for 0..299 insert(*bvh, 1000 + it, bvh.items[0].box);

    seen = bvh.items[0].box;

    wrong := 0;

    for bvh.items if it.handle >= 1000 && it.box != seen wrong += 1;

    expect(wrong == 0, tprint("% boxes read from freed memory", wrong));
} @test
