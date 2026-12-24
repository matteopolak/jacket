// Memory the structures keep and how the tree is handed to a GPU. A counting allocator counts the
// allocations a refilled grid makes; the exported arrays are walked on the CPU like a shader would.
#import "Basic";
#import "Sort";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";

// ---- Counting allocations ----

Alloc_Count :: struct {
    backing: Allocator;
    allocations: s64;
}

count_allocs :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    counts := cast(*Alloc_Count) data;

    if mode == .ALLOCATE || mode == .RESIZE counts.allocations += 1;

    return counts.backing.proc(mode, size, old_size, old_memory, counts.backing.data);
}

// A deterministic spread of boxes: item `i` sits on a tilted lattice, so cells hold several items.
box_of_item :: (i: int, shift: float32) -> Aabb3 {
    x := cast(float32) ((i * 37) % 50) + shift;
    y := cast(float32) ((i * 11) % 30);
    z := cast(float32) ((i * 7) % 20);

    return .{ Vec3.{ x, y, z }, Vec3.{ x + 1.5, y + 2, z + 1 } };
}

fill_grid :: (grid: *Grid(3, float32, int), count: int, shift: float32) {
    for i: 0..count - 1 insert(grid, i, box_of_item(i, shift));
}

// ---- The grid ----

// After one fill and clear, refilling with the same items or fewer allocates nothing, over and over.
refilling_a_cleared_grid_allocates_nothing :: () {
    counts := Alloc_Count.{ backing = context.allocator };
    grid: Grid(3, float32, int);

    init(*grid, 4, .{ count_allocs, *counts });
    defer free(*grid);

    // The first fill, and the first clear, which sets the cell lists aside.
    fill_grid(*grid, 300, 0);
    clear(*grid);
    expect(counts.allocations > 0);

    before := counts.allocations;

    for frame: 0..4 {
        fill_grid(*grid, 300 - frame * 20, 0);
        expect(grid.count == 300 - frame * 20);
        clear(*grid);
    }

    expect(counts.allocations == before, tprint("% allocations in steady state", counts.allocations - before));
} @test

// The reused lists still answer queries like fresh ones.
a_refilled_grid_answers_like_a_fresh_one :: () {
    reused: Grid(3, float32, int);
    fresh: Grid(3, float32, int);

    init(*reused, 4);
    init(*fresh, 4);
    defer free(*reused);
    defer free(*fresh);

    fill_grid(*reused, 200, 3);
    clear(*reused);
    fill_grid(*reused, 150, 0);
    fill_grid(*fresh, 150, 0);

    a: [..] int;
    b: [..] int;

    defer array_free(a);
    defer array_free(b);

    probe := Aabb3.{ Vec3.{ 10, 5, 2 }, Vec3.{ 30, 20, 9 } };

    query(*reused, probe, *a);
    query(*fresh, probe, *b);
    expect(a.count > 0 && a.count == b.count, tprint("% and % found", a.count, b.count));

    for a expect(contains(*fresh, it) && b[0] >= 0);
    for b expect(contains(*reused, it));
} @test

// ---- The exported tree ----

build_tree :: (bvh: *Bvh(3, float32, int), count: int) {
    items: [..] Bvh_Item(3, float32, int);
    defer array_free(items);

    for i: 0..count - 1 array_add(*items, .{ i, box_of_item(i, 0) });
    build(bvh, items);
}

// The most items a leaf holds is the option, whatever the tree; the default is one item a leaf.
leaf_size_bounds_the_leaves :: () {
    bvh: Bvh(3, float32, int);

    build_tree(*bvh, 300);
    defer free(*bvh);

    nodes: [..] Bvh_Gpu_Node;
    indices: [..] u32;

    defer array_free(nodes);
    defer array_free(indices);

    export_gpu(*bvh, *nodes, *indices);
    expect(nodes.count == 2 * 300 - 1, tprint("% nodes by default", nodes.count));
    expect(indices.count == 300);

    previous := nodes.count;

    for size: int.[2, 3, 8, 64, 1000] {
        export_gpu(*bvh, *nodes, *indices, size);

        seen: [300] bool;
        total := 0;
        most := 0;

        for nodes if it.count > 0 {
            most = max(most, cast(int) it.count);
            total += cast(int) it.count;

            for k: 0..cast(int) it.count - 1 {
                index := indices[cast(int) it.first + k];
                expect(!seen[index], "an item in two leaves");
                seen[index] = true;
            }
        }

        expect(most <= size, tprint("leaf of % with size %", most, size));
        expect(total == 300 && indices.count == 300, tprint("% items in leaves", total));
        expect(nodes.count < previous, tprint("size % kept % nodes", size, nodes.count));
        previous = nodes.count;
    }

    // One leaf holds the lot.
    export_gpu(*bvh, *nodes, *indices, 300);
    expect(nodes.count == 1 && nodes[0].count == 300);
} @test

// Whether the node of a flat tree meets the box, as a shader tests it.
node_meets :: (node: Bvh_Gpu_Node, box: Aabb3) -> bool {
    for axis: 0..2 {
        if node.max[axis] < box.min.e[axis] || node.min[axis] > box.max.e[axis] return false;
    }

    return true;
}

// Walking the exported arrays finds the items the tree's own query finds, at every leaf size.
exported_arrays_round_trip :: () {
    bvh: Bvh(3, float32, int);

    build_tree(*bvh, 250);
    defer free(*bvh);

    nodes: [..] Bvh_Gpu_Node;
    indices: [..] u32;
    walked: [..] int;
    expected: [..] int;
    stack: [..] u32;

    defer array_free(nodes);
    defer array_free(indices);
    defer array_free(walked);
    defer array_free(expected);
    defer array_free(stack);

    probes := Aabb3.[
        .{ Vec3.{ 0, 0, 0 }, Vec3.{ 5, 5, 5 } },
        .{ Vec3.{ 10, 5, 2 }, Vec3.{ 30, 20, 9 } },
        .{ Vec3.{ -10, -10, -10 }, Vec3.{ 100, 100, 100 } },
        .{ Vec3.{ 200, 0, 0 }, Vec3.{ 210, 5, 5 } },
    ];

    for size: int.[1, 2, 4, 16] {
        export_gpu(*bvh, *nodes, *indices, size);

        for probe: probes {
            walked.count = 0;
            expected.count = 0;
            stack.count = 0;
            array_add(*stack, 0);

            while stack.count > 0 {
                node := nodes[stack[stack.count - 1]];

                stack.count -= 1;
                if !node_meets(node, probe) continue;

                if node.count == 0 {
                    array_add(*stack, node.first);
                    array_add(*stack, node.first + 1);
                } else {
                    for k: 0..cast(int) node.count - 1 {
                        item := bvh.items[indices[cast(int) node.first + k]];
                        if overlaps(probe, item.box) array_add(*walked, item.handle);
                    }
                }
            }

            query(*bvh, probe, *expected);
            quick_sort(walked, (a, b) => a - b);
            quick_sort(expected, (a, b) => a - b);

            expect(walked.count == expected.count, tprint("size %: % found, % expected", size, walked.count, expected.count));
            for walked expect(it == expected[it_index]);
        }
    }
} @test

// An empty tree exports nothing, and a second export replaces the first.
export_replaces_and_handles_empty :: () {
    bvh: Bvh(3, float32, int);

    nodes: [..] Bvh_Gpu_Node;
    indices: [..] u32;

    defer array_free(nodes);
    defer array_free(indices);

    export_gpu(*bvh, *nodes, *indices);
    expect(nodes.count == 0 && indices.count == 0);

    build_tree(*bvh, 10);
    defer free(*bvh);

    export_gpu(*bvh, *nodes, *indices);
    export_gpu(*bvh, *nodes, *indices);
    expect(nodes.count == 19 && indices.count == 10);
    expect(size_of(Bvh_Gpu_Node) == 32);
} @test

// A float64 box is rounded outward, so the node a shader tests still holds its items.
a_float64_tree_exports_boxes_that_hold_the_originals :: () {
    bvh: Bvh(3, float64, int);
    low := DVec3.{ 100000001, -100000001, 0.1 };
    high := DVec3.{ 100000003, -100000000.5, 0.7 };

    build(*bvh, Bvh_Item(3, float64, int).[.{ 0, .{ low, high } }, .{ 1, .{ DVec3.{ -1.0e300, 0, 1.0e-300 }, DVec3.{ 1.0e-300, 1, 1.0e300 } } }]);
    defer free(*bvh);

    nodes: [..] Bvh_Gpu_Node;
    indices: [..] u32;

    defer array_free(nodes);
    defer array_free(indices);

    export_gpu(*bvh, *nodes, *indices);

    for node: nodes if node.count > 0 {
        box := bvh.items[indices[node.first]].box;

        for axis: 0..2 {
            expect(cast(float64) node.min[axis] <= box.min.e[axis], tprint("min % above %", node.min[axis], box.min.e[axis]));
            expect(cast(float64) node.max[axis] >= box.max.e[axis], tprint("max % below %", node.max[axis], box.max.e[axis]));
        }
    }
} @test
