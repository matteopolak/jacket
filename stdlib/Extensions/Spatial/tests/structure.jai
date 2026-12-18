// Hand-worked cases: the cost of a tree (the surface heuristic of the build and Box2D's choice of a
// sibling), where each structure gets its memory, boxes far from the origin, and misuse.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";

// ---- Surface area (the cost of a tree) ----

// The cost is the total surface area of the inner boxes (the perimeter in 2D). By hand: a unit box
// next to another has a union of 2 by 1 by 1, with area 2 * (2 + 2 + 1) = 10.
two_boxes_cost_the_area_of_their_union :: () {
    bvh: Bvh(3, float32, int);

    build(*bvh, Bvh_Item(3, float32, int).[
        .{ 1, .{ Vec3.ZERO, Vec3.ONE } },
        .{ 2, .{ Vec3.{ 1, 0, 0 }, Vec3.{ 2, 1, 1 } } },
    ]);
    defer free(*bvh);

    expect(cost(*bvh) == 10, tprint("cost %", cost(*bvh)));
} @test

// With the boxes A = [0,1], B = [1,2] and C = [10,11] (each 1 by 1 by 1 in the other axes), pairing
// A with B first costs 2 * (2 + 2 + 1) = 10 for the pair and 2 * (11 + 11 + 1) = 46 for the root; the
// other pairings cost more (42 + 46 for B and C), so the surface area heuristic must give 56.
the_surface_area_heuristic_pairs_the_close_boxes :: () {
    items := Bvh_Item(3, float32, int).[
        .{ 1, .{ Vec3.ZERO, Vec3.ONE } },
        .{ 2, .{ Vec3.{ 1, 0, 0 }, Vec3.{ 2, 1, 1 } } },
        .{ 3, .{ Vec3.{ 10, 0, 0 }, Vec3.{ 11, 1, 1 } } },
    ];

    for layout: 0..2 {
        bvh: Bvh(3, float32, int);

        defer free(*bvh);

        if layout == 0 {
            build(*bvh, items);
        } else if layout == 1 {
            build(*bvh, items, .{ bins = 2 });
        } else {
            build(*bvh, Bvh_Item(3, float32, int).[items[2], items[0], items[1]]);
        }

        expect(cost(*bvh) == 56, tprint("layout %: cost %", layout, cost(*bvh)));
    }
} @test

// Box2D's dynamic tree hangs a new leaf beside the leaf that grows the boxes least (b2DynamicTree
// FindBestSibling, a branch and bound search of the surface area cost), then rotates. A third box
// beside the first of two far apart ones, A = [0,1]x[0,1], B = [10,11]x[0,1], C = [1,2]x[0,1], is
// paired with A: the perimeters are 6 for A and C, and 24 for the root, 30 in all. Pairing C with
// B would give 22 + 24.
inserting_a_box_pairs_it_with_its_neighbor :: () {
    a := Aabb2.{ Vec2.ZERO, Vec2.ONE };
    b := Aabb2.{ Vec2.{ 10, 0 }, Vec2.{ 11, 1 } };
    c := Aabb2.{ Vec2.{ 1, 0 }, Vec2.{ 2, 1 } };

    orders := int.[1, 2, 3, 2, 1, 3, 3, 2, 1, 2, 3, 1];

    for k: 0..3 {
        bvh: Bvh(2, float32, int);

        defer free(*bvh);

        boxes := Aabb2.[a, b, c];

        for j: 0..2 {
            h := orders[k * 3 + j];
            insert(*bvh, h, boxes[h - 1]);
        }

        expect(cost(*bvh) == 30, tprint("order %: cost %", k, cost(*bvh)));
    }
} @test

// ---- Inspecting ----

Visited :: struct {
    first: Aabb3;
    leaves: [..] Aabb3;
    inner: int;
    inner_area: float32;
}

record_box :: (box: Aabb3, leaf: bool, data: *void) {
    visited := cast(*Visited) data;

    if visited.leaves.count == 0 && visited.inner == 0 visited.first = box;

    if leaf {
        array_add(*visited.leaves, box);
    } else {
        visited.inner += 1;
        visited.inner_area += surface_area(box);
    }
}

// Every item's box comes once as a leaf, the root comes first and holds them all, and the inner
// boxes are the ones the cost adds up, after a build and after edits.
visiting_a_tree_gives_every_leaf_once_and_the_root_first :: () {
    items := diagonal(40);

    defer array_free(items);
    bvh: Bvh(3, float32, int);

    build(*bvh, items);
    defer free(*bvh);

    for edited: 0..1 {
        if edited {
            for items if it_index % 4 == 0 delete(*bvh, it.handle);
            for items if it_index % 4 == 1 move(*bvh, it.handle, .{ Vec3.{ 50, 0, 0 }, Vec3.{ 51, 2, 1 } });
        }

        visited: Visited;

        defer array_free(visited.leaves);
        visit_boxes(*bvh, record_box, *visited);

        expect(visited.leaves.count == bvh.items.count, tprint("% leaves for % items", visited.leaves.count, bvh.items.count));
        expect(visited.inner == bvh.items.count - 1, tprint("% inner boxes", visited.inner));
        expect(visited.inner_area == cost(*bvh), tprint("inner area % against cost %", visited.inner_area, cost(*bvh)));

        whole: Aabb3;

        for bvh.items {
            whole = merge(whole, it.box);
            found := 0;

            for leaf: visited.leaves if leaf == it.box found += 1;

            expect(found >= 1, tprint("item % is not a leaf", it.handle));
        }

        expect(visited.first == whole, "the root comes first");
    }

    nothing: Bvh(3, float32, int);
    visited: Visited;

    visit_boxes(*nothing, record_box, *visited);
    expect(visited.leaves.count == 0 && visited.inner == 0, "an empty tree has no boxes");
} @test

// ---- Allocators ----

// Boxes along a diagonal, 40 of them, each overlapping its neighbors.
diagonal :: (count: int) -> [..] Bvh_Item(3, float32, int) {
    items: [..] Bvh_Item(3, float32, int);

    for 0..count - 1 {
        x := cast(float32) it * 0.75;
        array_add(*items, .{ it + 10, .{ Vec3.{ x, x, 0 }, Vec3.{ x + 1, x + 1, 1 } } });
    }

    return items;
}

everything_the_grid_holds_comes_from_its_own_allocator :: () {
    grid: Grid(3, float32, int);
    own: Tally;
    other: Tally;

    items := diagonal(40);

    defer array_free(items);

    {
        push_allocator(tally_proc, *other);
        init(*grid, 2, .{ tally_proc, *own });

        for items insert(*grid, it.handle, it.box);
        for items move(*grid, it.handle, items[(it_index + 1) % items.count].box);
        for items if it_index % 3 == 0 delete(*grid, it.handle);

        clear(*grid);
        insert(*grid, 1, .{ Vec3.ZERO, Vec3.ONE });
    }

    expect(own.allocations > 0, "the grid allocates");
    expect(own.outstanding > 0, "the grid holds memory");
    expect(other.allocations == 0, tprint("% allocations from the context allocator", other.allocations));

    {
        push_allocator(tally_proc, *other);
        free(*grid);
    }

    expect(own.outstanding == 0, tprint("% blocks left after free", own.outstanding));
    expect(other.allocations == 0 && other.outstanding == 0, "free touched the context allocator");
} @test

everything_the_tree_holds_comes_from_its_own_allocator :: () {
    bvh: Bvh(3, float32, int);
    own: Tally;
    other: Tally;

    items := diagonal(40);

    defer array_free(items);

    {
        push_allocator(tally_proc, *other);
        build(*bvh, items, .{}, .{ tally_proc, *own });

        for items if it_index % 2 == 0 delete(*bvh, it.handle);
        for items if it_index % 2 == 0 insert(*bvh, it.handle, it.box);
        for items move(*bvh, it.handle, items[(it_index + 1) % items.count].box);

        insert(*bvh, 1, .{ Vec3.ZERO, Vec3.ONE });
    }

    expect(own.allocations > 0, "the tree allocates");
    expect(other.allocations == 0, tprint("% allocations from the context allocator", other.allocations));

    {
        // Rebuilding copies the items first, with the context allocator, and frees the copy.
        push_allocator(tally_proc, *other);
        rebuild(*bvh);
        expect(other.outstanding == 0, tprint("rebuild left % blocks of the context allocator", other.outstanding));
        other = .{};
    }

    {
        push_allocator(tally_proc, *other);
        free(*bvh);
    }

    expect(own.outstanding == 0, tprint("% blocks left after free", own.outstanding));
    expect(other.allocations == 0 && other.outstanding == 0, "free touched the context allocator");
} @test

// ---- Far away ----

// A cell number is kept within a billion cells of the origin, so boxes much farther than that share
// the outermost cells. Each query must still return only the boxes it meets.
boxes_beyond_the_range_of_cell_numbers_are_still_told_apart :: () {
    grid: Grid(2, float32, int);

    init(*grid, 1);
    defer free(*grid);

    xs := float32.[1.5e9, 2.5e9, 4.0e9, -1.5e9, -2.5e9, 1.0e12, -1.0e12, 0];

    for xs insert(*grid, it_index, Aabb2.{ Vec2.{ it, 0 }, Vec2.{ it + 1000, 1 } });

    found: [..] int;

    defer array_free(found);

    for xs {
        found.count = 0;
        query(*grid, Aabb2.{ Vec2.{ it + 500, 0 }, Vec2.{ it + 600, 1 } }, *found);
        expect(found.count == 1 && found[0] == it_index, tprint("item %: found % items", it_index, found.count));
    }

    found.count = 0;
    query(*grid, Aabb2.{ Vec2.{ 1.0e12 - 100000, 0 }, Vec2.{ 1.0e12 + 100000, 1 } }, *found);
    expect(found.count == 1 && found[0] == 5, tprint("near 1e12: % items", found.count));
} @test

// ---- Misuse ----

building_over_a_duplicate_handle_fails_an_assert :: () {
    items := Bvh_Item(2, float32, int).[
        .{ 1, .{ Vec2.ZERO, Vec2.ONE } },
        .{ 1, .{ Vec2.{ 5, 5 }, Vec2.{ 6, 6 } } },
    ];
    bvh: Bvh(2, float32, int);

    build(*bvh, items);
    free(*bvh);
} @test @should_fail
