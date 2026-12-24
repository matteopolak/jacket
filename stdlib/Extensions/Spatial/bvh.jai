// The BVH: a binary tree of boxes over a set of items. It is built top-down with the surface area
// heuristic, and items can then be inserted, removed and moved one at a time. Insertion picks the
// sibling that grows the tree's boxes least and rotates subtrees to keep it balanced, the design
// of Box2D's dynamic tree (Erin Catto, MIT license; erincatto/box2d at commit 178495ba, whose
// license is in LICENSE-box2d beside this file).

// ---- Build ----

// Builds the tree over `items`, copying them, with `allocator` as the allocator for everything it
// holds from now on (`context.allocator` by default). Handles must be unique. A tree that already
// holds items is freed first. `options` picks the split: see [Bvh_Options]. Call [free] to free the
// tree. Building takes about `n log n` steps. A tree can also start empty and grow with [insert], but
// building over the whole set gives the better tree.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// items := Bvh_Item(3, float32, int).[
//     .{ 1, Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE } },
//     .{ 2, Aabb3.{ min = Vec3.{ 5, 0, 0 }, max = Vec3.{ 6, 1, 1 } } },
//     .{ 3, Aabb3.{ min = Vec3.{ 0, 5, 0 }, max = Vec3.{ 1, 6, 1 } } },
// ];
// bvh: Bvh(3, float32, int);
// build(*bvh, items);
// defer free(*bvh);
// assert(bvh.items.count == 3);
// ```
build :: (bvh: *$B/Bvh, items: [] Bvh_Item(B.N, B.T, B.Handle), options: Bvh_Options = .{}, allocator: Allocator = context.allocator) {
    // `items` may be a view of the tree's own items, which freeing the tree would take with it.
    source := items;
    copy: [] Bvh_Item(B.N, B.T, B.Handle);

    defer array_free(copy);

    if items.data >= bvh.items.data && items.data < bvh.items.data + bvh.items.allocated {
        copy = array_copy(items);
        source = copy;
    }

    if bvh.allocator.proc free(bvh);

    bvh.* = .{};
    bvh.allocator = allocator;
    push_allocator(allocator);

    array_reserve(*bvh.items, source.count);
    array_reserve(*bvh.leaves, source.count);

    for source {
        slot, added := Hash_Map.entry(*bvh.slots, it.handle);

        assert(added, "Spatial: build needs unique handles");
        slot.* = bvh.items.count;
        array_add(*bvh.items, it);
        array_add(*bvh.leaves, -1);
    }

    if items.count == 0 return;

    bins := min(smax(options.bins, 0), MAX_BINS);

    stack: [..] Work;

    defer array_free(stack);

    array_reserve(*bvh.nodes, 2 * items.count - 1);
    bvh.root = alloc_node(bvh);
    array_add(*stack, Work.{ bvh.root, 0, cast(s32) items.count, 0 });

    while stack.count > 0 {
        work := stack[stack.count - 1];

        stack.count -= 1;

        range := array_view(bvh.items, work.start, work.count);
        box: Aabb(B.N, B.T);
        centers: Aabb(B.N, B.T);

        for range {
            box = merge(box, it.box);
            centers = merge(centers, center(it.box));
        }

        bvh.nodes[work.node].box = box;

        if work.count == 1 {
            bvh.nodes[work.node].item = work.start;
            bvh.leaves[work.start] = work.node;
            continue;
        }

        // Deep down, halve at the median so that the tree stays shallow whatever the boxes are.
        left_count := split_range(range, box, centers, ifx work.depth >= SPLIT_DEPTH then 0 else bins);

        left := alloc_node(bvh);
        right := alloc_node(bvh);

        bvh.nodes[work.node].left = left;
        bvh.nodes[work.node].right = right;
        bvh.nodes[left].parent = work.node;
        bvh.nodes[right].parent = work.node;

        array_add(*stack, Work.{ right, work.start + cast(s32) left_count, work.count - cast(s32) left_count, work.depth + 1 });
        array_add(*stack, Work.{ left, work.start, cast(s32) left_count, work.depth + 1 });
    }

    // Children are allocated after their parent, so one pass from the end sees them first.
    i := bvh.nodes.count - 1;

    while i >= 0 {
        node := *bvh.nodes[i];
        if node.left >= 0 node.height = 1 + smax(bvh.nodes[node.left].height, bvh.nodes[node.right].height);
        i -= 1;
    }

    // Splitting reordered the items: point each handle at its final position.
    for bvh.items Hash_Map.find(*bvh.slots, it.handle).* = it_index;
}

// Frees everything the tree holds. It can be built again with [build].
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } }]);
// free(*bvh);
// assert(bvh.items.count == 0);
// ```
free :: (bvh: *$B/Bvh) {
    push_allocator(bvh.allocator);

    array_reset(*bvh.nodes);
    array_reset(*bvh.items);
    array_reset(*bvh.leaves);
    Hash_Map.free(*bvh.slots);
    bvh.root = -1;
    bvh.free = -1;
}

// Builds the tree again over the items it holds, with their current boxes. A tree that has seen many
// [insert]s, [delete]s and [move]s stays balanced but its boxes overlap more than a fresh tree's;
// rebuilding restores the best query speed. [cost] says how far a tree has drifted. The order of
// items, and so of results, may change.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } }]);
// defer free(*bvh);
// move(*bvh, 1, Aabb2.{ min = Vec2.{ 9, 9 }, max = Vec2.{ 10, 10 } });
// rebuild(*bvh);
// found: [..] int;
// defer array_free(found);
// query(*bvh, Aabb2.{ min = Vec2.{ 8, 8 }, max = Vec2.{ 11, 11 } }, *found);
// assert(found.count == 1);
// ```
rebuild :: (bvh: *$B/Bvh, options: Bvh_Options = .{}) {
    allocator := bvh.allocator;
    copy := array_copy(bvh.items);
    defer array_free(copy);
    build(bvh, copy, options, allocator);
}

// ---- Editing ----

// Adds the item `handle` with the box `box` and returns true, or returns false and changes nothing
// when `handle` is already in the tree (use [move] to change its box). A tree that was never built
// starts empty and uses `context.allocator`. Insertion costs about `log n` steps. The box must be
// finite; an empty box is kept but no query finds it.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// defer free(*bvh);
// assert(insert(*bvh, 7, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE }));
// assert(!insert(*bvh, 7, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE }));
// assert(bvh.items.count == 1);
// ```
insert :: (bvh: *$B/Bvh, handle: B.Handle, box: Aabb(B.N, B.T)) -> bool {
    if !bvh.allocator.proc bvh.allocator = context.allocator;

    push_allocator(bvh.allocator);

    slot, added := Hash_Map.entry(*bvh.slots, handle);
    if !added return false;

    index := bvh.items.count;
    // `box` may be a box of this tree, which adding to the lists below can move.
    own_box := box;

    slot.* = index;
    array_add(*bvh.items, .{ handle, own_box });

    leaf := alloc_node(bvh);

    bvh.nodes[leaf].box = own_box;
    bvh.nodes[leaf].item = cast(s32) index;
    array_add(*bvh.leaves, leaf);
    insert_leaf(bvh, leaf);
    keep_shallow(bvh);

    return true;
}

// Takes the item out. Returns false when `handle` is not in the tree. Removal costs about `log n`
// steps, and the order of the remaining items may change.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[
//     .{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } },
//     .{ 2, Aabb2.{ min = Vec2.{ 4, 4 }, max = Vec2.{ 5, 5 } } },
// ]);
// defer free(*bvh);
// assert(delete(*bvh, 1) && !delete(*bvh, 1));
// assert(bvh.items.count == 1 && !contains(*bvh, 1));
// ```
delete :: (bvh: *$B/Bvh, handle: B.Handle) -> bool {
    push_allocator(bvh.allocator);

    index, found := Hash_Map.delete(*bvh.slots, handle);
    if !found return false;

    leaf := bvh.leaves[index];
    last := bvh.items.count - 1;

    remove_leaf(bvh, leaf);
    free_node(bvh, leaf);

    if index != last {
        // The last item takes the freed place.
        bvh.items[index] = bvh.items[last];
        bvh.leaves[index] = bvh.leaves[last];
        bvh.nodes[bvh.leaves[index]].item = cast(s32) index;
        Hash_Map.find(*bvh.slots, bvh.items[index].handle).* = index;
    }

    bvh.items.count -= 1;
    bvh.leaves.count -= 1;

    return true;
}

// Gives the item a new box, taking effect at once. Returns false when `handle` is not in the tree.
// Moving costs about as much as [delete] and [insert] together. When most items move every frame,
// [rebuild] each frame can be cheaper, and a [Grid] is better still for items of a similar size.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } }]);
// defer free(*bvh);
// assert(move(*bvh, 1, Aabb2.{ min = Vec2.{ 9, 9 }, max = Vec2.{ 10, 10 } }));
// found: [..] int;
// defer array_free(found);
// query(*bvh, Aabb2.{ min = Vec2.{ 8, 8 }, max = Vec2.{ 11, 11 } }, *found);
// assert(found.count == 1);
// ```
move :: (bvh: *$B/Bvh, handle: B.Handle, box: Aabb(B.N, B.T)) -> bool {
    push_allocator(bvh.allocator);

    slot := Hash_Map.find(*bvh.slots, handle);
    if !slot return false;

    index := slot.*;

    if bvh.items[index].box == box return true;

    leaf := bvh.leaves[index];

    bvh.items[index].box = box;
    remove_leaf(bvh, leaf);
    bvh.nodes[leaf].box = box;
    insert_leaf(bvh, leaf);
    keep_shallow(bvh);

    return true;
}

// How costly the tree is to search: the total surface area (perimeter in 2D) of its inner boxes. Boxes
// that overlap less give a smaller cost and faster queries. Compare a tree with a fresh one over the
// same items to decide whether to [rebuild].
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[
//     .{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } },
//     .{ 2, Aabb2.{ min = Vec2.{ 1, 0 }, max = Vec2.{ 2, 1 } } },
// ]);
// defer free(*bvh);
// assert(cost(*bvh) == 6);
// ```
cost :: (bvh: *$B/Bvh) -> B.T {
    total: B.T = 0;

    for bvh.nodes {
        if it.height > 0 total += box_area(it.box);
    }

    return total;
}

// Whether the tree holds `handle`.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } }]);
// defer free(*bvh);
// assert(contains(*bvh, 1) && !contains(*bvh, 2));
// ```
contains :: (bvh: *$B/Bvh, handle: B.Handle) -> bool {
    return Hash_Map.contains(*bvh.slots, handle);
}

// ---- Queries ----

// Adds to `results` the handle of every item whose box overlaps `shape`, in no particular order.
// `shape` is as for the grid's [query]: an [Aabb], [Sphere], [Obb], [Capsule], [Segment] or
// [Triangle]. The results array is yours to free.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(3, float32, string);
// build(*bvh, Bvh_Item(3, float32, string).[
//     .{ "tree", Aabb3.{ min = Vec3.ZERO, max = Vec3.{ 1, 5, 1 } } },
//     .{ "rock", Aabb3.{ min = Vec3.{ 30, 0, 0 }, max = Vec3.{ 32, 2, 2 } } },
// ]);
// defer free(*bvh);
// found: [..] string;
// defer array_free(found);
// query(*bvh, Sphere3.{ center = Vec3.{ 3, 1, 0 }, radius = 2.5 }, *found);
// assert(found.count == 1 && found[0] == "tree");
// ```
query :: (bvh: *$B/Bvh, shape: $S, results: *[..] B.Handle) {
    if bvh.root < 0 return;

    stack: [MAX_DEPTH + 2] s32;

    stack[0] = bvh.root;
    top := 1;

    while top > 0 {
        top -= 1;
        node := bvh.nodes[stack[top]];
        if !overlaps(shape, node.box) continue;

        if node.left < 0 {
            array_add(results, bvh.items[node.item].handle);
        } else {
            stack[top] = node.right;
            stack[top + 1] = node.left;
            top += 2;
        }
    }
}

// Adds to `results` the handle of every item whose box touches the ball of the given center and
// radius.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[
//     .{ 1, Aabb2.{ min = Vec2.{ 3, 0 }, max = Vec2.{ 4, 1 } } },
//     .{ 2, Aabb2.{ min = Vec2.{ 9, 0 }, max = Vec2.{ 10, 1 } } },
// ]);
// defer free(*bvh);
// found: [..] int;
// defer array_free(found);
// query_radius(*bvh, Vec2.ZERO, 5, *found);
// assert(found.count == 1 && found[0] == 1);
// ```
query_radius :: (bvh: *$B/Bvh, center: Vec(B.N, B.T), radius: B.T, results: *[..] B.Handle) {
    query(bvh, Sphere(B.N, B.T).{ center, radius }, results);
}

// Adds to `results` the handle of every item whose box is at least partly inside the 3D view volume.
// Subtrees wholly inside are taken without testing their items, and ones wholly outside are skipped.
// As with [classify], an item outside but near a corner of the volume can be reported, never the
// reverse.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(3, float32, int);
// build(*bvh, Bvh_Item(3, float32, int).[
//     .{ 1, Aabb3.{ min = Vec3.{ -1, -1, -6 }, max = Vec3.{ 1, 1, -5 } } },
//     .{ 2, Aabb3.{ min = Vec3.{ -1, -1, 5 }, max = Vec3.{ 1, 1, 6 } } },
// ]);
// defer free(*bvh);
// f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 100));
// found: [..] int;
// defer array_free(found);
// query_frustum(*bvh, f, *found);
// assert(found.count == 1 && found[0] == 1);
// ```
query_frustum :: (bvh: *$B/Bvh, frustum: $F/Frustum_Of, results: *[..] B.Handle) {
    if bvh.root < 0 return;

    stack: [MAX_DEPTH + 2] s32;
    inside: [MAX_DEPTH + 2] bool;

    stack[0] = bvh.root;
    top := 1;

    while top > 0 {
        top -= 1;
        node := bvh.nodes[stack[top]];
        wholly := inside[top];

        if !wholly {
            state := classify(frustum, node.box);
            if state == .OUTSIDE continue;
            wholly = state == .INSIDE;
        }

        if node.left < 0 {
            // A node inside the volume is not classified, so an empty box is turned away here.
            if !is_empty(node.box) array_add(results, bvh.items[node.item].handle);
        } else {
            stack[top] = node.right;
            inside[top] = wholly;
            stack[top + 1] = node.left;
            inside[top + 1] = wholly;
            top += 2;
        }
    }
}

// The nearest item along the ray, as `(handle, distance, found)`, decided by your exact test.
// The tree finds items whose boxes the ray meets, nearest first, and calls `callback` for each
// one with its handle, the ray, the farthest distance worth finding (the nearest hit so far, or
// `max_distance`) and `data`. The callback returns `(distance, true)` when the ray hits the item's
// real shape at that distance (not beyond the given limit), or `(0, false)`. A box that lies farther
// than the best hit is never passed to it. Distances count in lengths of `ray.direction`.
// With no hit, or no item within `max_distance`, `found` is false.
//
// When several items are hit at one distance, the one returned is not specified.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// // Each item's exact shape is a sphere in its box; `spheres` is looked up by handle.
// Scene :: struct {
//     spheres: [2] Sphere3;
// }
//
// exact :: (handle: int, ray: Ray3, limit: float32, data: *void) -> float32, bool {
//     scene := cast(*Scene) data;
//     hit, ok := raycast(ray, scene.spheres[handle], limit);
//     return hit.distance, ok;
// }
//
// scene := Scene.{ spheres = .[.{ Vec3.ZERO, 1 }, .{ Vec3.{ 0, 0, -5 }, 1 }] };
// bvh: Bvh(3, float32, int);
// build(*bvh, Bvh_Item(3, float32, int).[
//     .{ 0, bounds(scene.spheres[0]) },
//     .{ 1, bounds(scene.spheres[1]) },
// ]);
// defer free(*bvh);
// ray := Ray3.{ origin = Vec3.{ 0, 0, 10 }, direction = Vec3.NEG_Z };
// handle, distance, found := raycast(*bvh, ray, exact, *scene);
// assert(found && handle == 0 && distance == 9);
// ```
raycast :: (bvh: *$B/Bvh, ray: Ray(B.N, B.T), callback: (B.Handle, Ray(B.N, B.T), B.T, *void) -> (B.T, bool), data: *void = null, max_distance: B.T = Math.FLOAT32_INFINITY) -> B.Handle, B.T, bool {
    return search_ray(bvh, ray, callback, data, max_distance);
}

// The nearest item along the ray, by its box alone: the same search as [raycast] with the item
// boxes as their exact shape. The hit distance is where the ray enters the box.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(3, float32, int);
// build(*bvh, Bvh_Item(3, float32, int).[
//     .{ 1, Aabb3.{ min = Vec3.{ -1, -1, -3 }, max = Vec3.{ 1, 1, -2 } } },
//     .{ 2, Aabb3.{ min = Vec3.{ -1, -1, -9 }, max = Vec3.{ 1, 1, -8 } } },
// ]);
// defer free(*bvh);
// ray := Ray3.{ origin = Vec3.ZERO, direction = Vec3.NEG_Z };
// handle, distance, found := raycast_boxes(*bvh, ray);
// assert(found && handle == 1 && distance == 2);
// ```
raycast_boxes :: (bvh: *$B/Bvh, ray: Ray(B.N, B.T), max_distance: B.T = Math.FLOAT32_INFINITY) -> B.Handle, B.T, bool {
    return search_ray(bvh, ray, null, null, max_distance);
}

// ---- Inspecting ----

// Calls `callback` with the box of every node of the tree, to draw it or measure it: each item's
// own box as a leaf (`leaf` true), and the box around each group of nodes below it. A parent comes
// before its children, and the root first. The order is otherwise not specified.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[
//     .{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } },
//     .{ 2, Aabb2.{ min = Vec2.{ 4, 0 }, max = Vec2.{ 5, 1 } } },
// ]);
// defer free(*bvh);
// count :: (box: Aabb2, leaf: bool, data: *void) {
//     (cast(*[2] int) data).*[cast(int) leaf] += 1;
// }
// counts: [2] int;
// visit_boxes(*bvh, count, *counts);
// assert(counts[0] == 1 && counts[1] == 2);
// ```
visit_boxes :: (bvh: *$B/Bvh, callback: (box: Aabb(B.N, B.T), leaf: bool, data: *void), data: *void = null) {
    if bvh.root < 0 return;

    stack: [MAX_DEPTH + 2] s32;

    stack[0] = bvh.root;
    top := 1;

    while top > 0 {
        top -= 1;
        node := bvh.nodes[stack[top]];
        leaf := node.left < 0;

        callback(node.box, leaf, data);

        if !leaf {
            stack[top] = node.right;
            stack[top + 1] = node.left;
            top += 2;
        }
    }
}

// Writes the tree as two flat arrays for a GPU buffer, replacing what they hold and keeping their
// memory. `nodes` is the tree, root first (empty for an empty tree), as [Bvh_Gpu_Node]s. `indices`
// holds the leaves' items as positions in `bvh.items`: entry `i` names the item `bvh.items[i]`, so
// the handle and box are there. A leaf holds at most `leaf_size` items, since every subtree of
// that many items or fewer becomes one leaf: 1, the default, is the tree as it is, and larger
// sizes give a smaller tree whose leaves are scanned. Editing the tree changes its item order,
// so export again after edits. The boxes are `float32` in any `T`: a `float64` bound that `float32`
// cannot hold is rounded outward, so each node still holds its items.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[
//     .{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } },
//     .{ 2, Aabb2.{ min = Vec2.{ 5, 5 }, max = Vec2.{ 6, 6 } } },
// ]);
// defer free(*bvh);
// nodes: [..] Bvh_Gpu_Node;
// indices: [..] u32;
// defer array_free(nodes);
// defer array_free(indices);
// export_gpu(*bvh, *nodes, *indices);
// assert(nodes.count == 3 && indices.count == 2 && nodes[0].count == 0);
// ```
export_gpu :: (bvh: *$B/Bvh, nodes: *[..] Bvh_Gpu_Node, indices: *[..] u32, leaf_size: int = 1) {
    assert(leaf_size >= 1, "Spatial: a leaf holds at least one item");
    nodes.count = 0;
    indices.count = 0;
    if bvh.root < 0 return;

    // The items under each node, from the children up: a preorder lists parents first.
    sizes: [..] s32;
    order: [..] s32;
    stack: [..] s32;
    pending: [..] Gpu_Work;

    defer array_free(sizes);
    defer array_free(order);
    defer array_free(stack);
    defer array_free(pending);

    array_resize(*sizes, bvh.nodes.count);
    array_add(*stack, bvh.root);

    while stack.count > 0 {
        node := stack[stack.count - 1];

        stack.count -= 1;
        array_add(*order, node);

        if bvh.nodes[node].left >= 0 {
            array_add(*stack, bvh.nodes[node].right);
            array_add(*stack, bvh.nodes[node].left);
        }
    }

    i := order.count - 1;

    while i >= 0 {
        node := order[i];
        sizes[node] = ifx bvh.nodes[node].left < 0 then 1 else sizes[bvh.nodes[node].left] + sizes[bvh.nodes[node].right];
        i -= 1;
    }

    array_add(nodes, .{});
    array_add(*pending, Gpu_Work.{ bvh.root, 0 });

    while pending.count > 0 {
        work := pending[pending.count - 1];
        node := bvh.nodes[work.node];

        pending.count -= 1;

        out: Bvh_Gpu_Node;

        for axis: 0..B.N - 1 {
            out.min[axis] = float32_at_most(node.box.min.e[axis]);
            out.max[axis] = -float32_at_most(-node.box.max.e[axis]);
        }

        if sizes[work.node] <= leaf_size {
            out.first = cast(u32) indices.count;
            out.count = cast(u32) sizes[work.node];

            // The leaf takes every item below the node, left to right.
            array_add(*stack, work.node);

            while stack.count > 0 {
                below := bvh.nodes[stack[stack.count - 1]];

                stack.count -= 1;

                if below.left < 0 {
                    array_add(indices, cast(u32) below.item);
                } else {
                    array_add(*stack, below.right);
                    array_add(*stack, below.left);
                }
            }
        } else {
            out.first = cast(u32) nodes.count;
            array_add(nodes, .{});
            array_add(nodes, .{});
            array_add(*pending, Gpu_Work.{ node.right, cast(s32) out.first + 1 });
            array_add(*pending, Gpu_Work.{ node.left, cast(s32) out.first });
        }

        nodes.*[work.slot] = out;
    }
}

#scope_module

// The tree is at most this deep, which sizes the stacks of the queries.
MAX_DEPTH :: 64;
MAX_BINS :: 64;
// Below this depth a build halves at the median, so a built tree is at most this plus 31 deep.
SPLIT_DEPTH :: 24;

// A tree node waiting to be written to a slot of the flat array by [export_gpu].
Gpu_Work :: struct {
    node: s32;
    slot: s32;
}

Work :: struct {
    node: s32;
    start: s32;
    count: s32;
    depth: s32;
}

// The surface area of a box, 0 for an empty one.
box_area :: (box: Aabb($N, $T)) -> T {
    if is_empty(box) return 0;
    return surface_area(box);
}

// A node from the free list, or a new one, reset to a leaf with no parent.
alloc_node :: (bvh: *$B/Bvh) -> s32 {
    if bvh.free >= 0 {
        index := bvh.free;

        bvh.free = bvh.nodes[index].parent;
        bvh.nodes[index] = .{};

        return index;
    }

    array_add(*bvh.nodes, .{});

    return cast(s32) bvh.nodes.count - 1;
}

// Puts the node on the free list, which links through `parent`.
free_node :: (bvh: *$B/Bvh, index: s32) {
    bvh.nodes[index] = .{};
    bvh.nodes[index].height = -1;
    bvh.nodes[index].parent = bvh.free;
    bvh.free = index;
}

// A tree grown by many inserts is balanced by rotations, which keep it shallow in practice but do
// not bound its depth; one too deep for the query stacks is built again.
keep_shallow :: (bvh: *$B/Bvh) {
    if bvh.nodes[bvh.root].height >= MAX_DEPTH - 8 rebuild(bvh);
}

// Hangs the leaf, whose box is set and which is not in the tree, beside the node whose union with
// it is cheapest, then refits and rotates on the way up.
insert_leaf :: (bvh: *$B/Bvh, leaf: s32) {
    bvh.nodes[leaf].parent = -1;

    if bvh.root < 0 {
        bvh.root = leaf;
        return;
    }

    leaf_box := bvh.nodes[leaf].box;
    index := bvh.root;

    // Walk down to the best sibling: stop when joining here costs less than joining either child.
    while bvh.nodes[index].left >= 0 {
        node := bvh.nodes[index];
        left := bvh.nodes[node.left];
        right := bvh.nodes[node.right];

        area := box_area(node.box);
        combined := box_area(merge(node.box, leaf_box));
        joined := 2 * combined;
        inherited := 2 * (combined - area);

        left_cost := box_area(merge(left.box, leaf_box)) + inherited;
        right_cost := box_area(merge(right.box, leaf_box)) + inherited;

        // A child that is a leaf gets a new parent: the whole union counts. An inner child only grows.
        if left.left >= 0 left_cost -= box_area(left.box);
        if right.left >= 0 right_cost -= box_area(right.box);

        if joined < left_cost && joined < right_cost break;

        index = ifx left_cost < right_cost then node.left else node.right;
    }

    sibling := index;
    old_parent := bvh.nodes[sibling].parent;
    parent := alloc_node(bvh);

    bvh.nodes[parent].parent = old_parent;
    bvh.nodes[parent].box = merge(leaf_box, bvh.nodes[sibling].box);
    bvh.nodes[parent].height = bvh.nodes[sibling].height + 1;
    bvh.nodes[parent].left = sibling;
    bvh.nodes[parent].right = leaf;
    bvh.nodes[sibling].parent = parent;
    bvh.nodes[leaf].parent = parent;

    if old_parent >= 0 {
        if bvh.nodes[old_parent].left == sibling {
            bvh.nodes[old_parent].left = parent;
        } else {
            bvh.nodes[old_parent].right = parent;
        }
    } else {
        bvh.root = parent;
    }

    refit_upward(bvh, bvh.nodes[leaf].parent);
}

// Takes the leaf out of the tree, along with its parent, which has no use with one child left. The
// leaf stays allocated.
remove_leaf :: (bvh: *$B/Bvh, leaf: s32) {
    if leaf == bvh.root {
        bvh.root = -1;
        return;
    }

    parent := bvh.nodes[leaf].parent;
    grand := bvh.nodes[parent].parent;
    sibling := ifx bvh.nodes[parent].left == leaf then bvh.nodes[parent].right else bvh.nodes[parent].left;

    bvh.nodes[leaf].parent = -1;
    bvh.nodes[sibling].parent = grand;

    if grand >= 0 {
        if bvh.nodes[grand].left == parent {
            bvh.nodes[grand].left = sibling;
        } else {
            bvh.nodes[grand].right = sibling;
        }

        free_node(bvh, parent);
        refit_upward(bvh, grand);
    } else {
        bvh.root = sibling;
        free_node(bvh, parent);
    }
}

// From the node up to the root: rotate where one child is much taller than the other, then take
// the height and box from the children.
refit_upward :: (bvh: *$B/Bvh, start: s32) {
    index := start;

    while index >= 0 {
        index = balance(bvh, index);

        node := *bvh.nodes[index];
        left := bvh.nodes[node.left];
        right := bvh.nodes[node.right];

        node.height = 1 + smax(left.height, right.height);
        node.box = merge(left.box, right.box);
        index = node.parent;
    }
}

// Rotates a node up when its children differ in height by more than one, and returns the node that
// now stands where `a` did.
balance :: (bvh: *$B/Bvh, a: s32) -> s32 {
    if bvh.nodes[a].left < 0 || bvh.nodes[a].height < 2 return a;

    b := bvh.nodes[a].left;
    c := bvh.nodes[a].right;
    difference := bvh.nodes[c].height - bvh.nodes[b].height;

    if difference > 1 {
        raise(bvh, a, c, b, false);
        return c;
    }

    if difference < -1 {
        raise(bvh, a, b, c, true);
        return b;
    }

    return a;
}

// Swaps the node `a` with its taller child `up`, which takes a's place under a's parent and keeps `a`
// and the shorter child `low` as its two children, putting the taller of its own children outside.
// `up_is_left` says which side of `a` the taller child was on.
raise :: (bvh: *$B/Bvh, a: s32, up: s32, low: s32, up_is_left: bool) {
    f := bvh.nodes[up].left;
    g := bvh.nodes[up].right;

    // `up` takes a's place under a's parent.
    bvh.nodes[up].parent = bvh.nodes[a].parent;
    bvh.nodes[a].parent = up;

    old_parent := bvh.nodes[up].parent;

    if old_parent >= 0 {
        if bvh.nodes[old_parent].left == a {
            bvh.nodes[old_parent].left = up;
        } else {
            bvh.nodes[old_parent].right = up;
        }
    } else {
        bvh.root = up;
    }

    // The taller grandchild stays under `up`; the other goes to a, next to `low`.
    stay, give := f, g;
    if bvh.nodes[g].height > bvh.nodes[f].height stay, give = g, f;

    bvh.nodes[up].left = a;
    bvh.nodes[up].right = stay;
    bvh.nodes[give].parent = a;

    if up_is_left {
        bvh.nodes[a].left = give;
        bvh.nodes[a].right = low;
    } else {
        bvh.nodes[a].left = low;
        bvh.nodes[a].right = give;
    }

    bvh.nodes[a].box = merge(bvh.nodes[low].box, bvh.nodes[give].box);
    bvh.nodes[a].height = 1 + smax(bvh.nodes[low].height, bvh.nodes[give].height);
    bvh.nodes[up].box = merge(bvh.nodes[a].box, bvh.nodes[stay].box);
    bvh.nodes[up].height = 1 + smax(bvh.nodes[a].height, bvh.nodes[stay].height);
}

// Partitions `range` in place into a lower and an upper part and returns the size of the lower one,
// which is at least 1 and less than the range. With `bins` of 2 or more it takes the split with
// the lowest surface area cost over that many bins along each axis; with fewer it halves the range
// at the median along the longest axis of the centers.
split_range :: (range: [] Bvh_Item($N, $T, $H), box: Aabb(N, T), centers: Aabb(N, T), bins: int) -> int {
    extent := centers.max - centers.min;

    if bins >= 2 {
        best_cost := infinity(T);
        best_axis := -1;
        best_split := 0;

        counts: [MAX_BINS] int;
        boxes: [MAX_BINS] Aabb(N, T);
        right_areas: [MAX_BINS] T;
        right_counts: [MAX_BINS] int;

        for axis: 0..N - 1 {
            if extent.e[axis] <= 0 continue;

            scale := cast(T) bins / extent.e[axis];

            for 0..bins - 1 {
                counts[it] = 0;
                boxes[it] = .{};
            }

            for range {
                b := bin_of(it.box, axis, centers.min.e[axis], scale, bins);
                counts[b] += 1;
                boxes[b] = merge(boxes[b], it.box);
            }

            // Cost of splitting after bin i: the left area times its count plus the right's.
            running: Aabb(N, T);
            running_count := 0;
            i := bins - 1;

            while i >= 1 {
                running = merge(running, boxes[i]);
                running_count += counts[i];
                right_areas[i - 1] = surface_area(running);
                right_counts[i - 1] = running_count;
                i -= 1;
            }

            running = .{};
            running_count = 0;

            for i: 0..bins - 2 {
                running = merge(running, boxes[i]);
                running_count += counts[i];

                if running_count == 0 || right_counts[i] == 0 continue;

                cost := surface_area(running) * cast(T) running_count + right_areas[i] * cast(T) right_counts[i];

                if cost < best_cost {
                    best_cost = cost;
                    best_axis = axis;
                    best_split = i;
                }
            }
        }

        if best_axis >= 0 {
            scale := cast(T) bins / extent.e[best_axis];
            low := 0;
            high := range.count - 1;

            // Hoare partition by bin index.
            while low <= high {
                if bin_of(range[low].box, best_axis, centers.min.e[best_axis], scale, bins) <= best_split {
                    low += 1;
                } else {
                    swap := range[low];
                    range[low] = range[high];
                    range[high] = swap;
                    high -= 1;
                }
            }

            if low > 0 && low < range.count return low;
        }
    }

    axis := 0;

    for i: 1..N - 1 {
        if extent.e[i] > extent.e[axis] axis = i;
    }

    half := range.count / 2;

    select_nth(range, half, axis);

    return half;
}

bin_of :: inline (box: Aabb($N, $T), axis: int, origin: T, scale: T, bins: int) -> int {
    c := (box.min.e[axis] + box.max.e[axis]) * cast(T) 0.5;
    b := cast(int) ((c - origin) * scale);
    return smax(smin(b, bins - 1), 0);
}

// Reorders `range` so that the item at index `k` is the one that would be there if the range were
// sorted by the center along `axis`, with no larger center before it and no smaller one after it.
select_nth :: (range: [] Bvh_Item($N, $T, $H), k: int, axis: int) {
    low := 0;
    high := range.count - 1;

    while low < high {
        pivot := (range[(low + high) / 2].box.min.e[axis] + range[(low + high) / 2].box.max.e[axis]);
        i := low;
        j := high;

        while i <= j {
            while range[i].box.min.e[axis] + range[i].box.max.e[axis] < pivot i += 1;
            while range[j].box.min.e[axis] + range[j].box.max.e[axis] > pivot j -= 1;

            if i <= j {
                swap := range[i];

                range[i] = range[j];
                range[j] = swap;
                i += 1;
                j -= 1;
            }
        }

        if k <= j {
            high = j;
        } else if k >= i {
            low = i;
        } else {
            break;
        }
    }
}

// The nearest-hit search shared by [raycast] and [raycast_boxes]; a null `callback` takes the item
// boxes as the shapes.
search_ray :: (bvh: *$B/Bvh, ray: Ray(B.N, B.T), callback: (B.Handle, Ray(B.N, B.T), B.T, *void) -> (B.T, bool), data: *void, max_distance: B.T) -> B.Handle, B.T, bool {
    best_handle: B.Handle;
    best := max_distance;
    found := false;

    if bvh.root < 0 || max_distance < 0 return best_handle, 0, false;

    stack: [MAX_DEPTH + 2] s32;
    entries: [MAX_DEPTH + 2] B.T;
    top := 0;

    enter, _, ok := ray_interval(ray, bvh.nodes[bvh.root].box);

    if !ok return best_handle, 0, false;

    stack[0] = bvh.root;
    entries[0] = smax(enter, 0);
    top = 1;

    while top > 0 {
        top -= 1;
        if entries[top] > best continue;

        node := bvh.nodes[stack[top]];

        if node.left < 0 {
            item := *bvh.items[node.item];
            distance: B.T;
            hit: bool;

            if callback {
                distance, hit = callback(item.handle, ray, best, data);
            } else {
                result, box_hit := raycast(ray, item.box, best);
                distance, hit = result.distance, box_hit;
            }

            if hit && distance <= best && (!found || distance < best) {
                found = true;
                best = distance;
                best_handle = item.handle;
            }
        } else {
            left := node.left;
            right := node.right;
            left_enter, _, left_ok := ray_interval(ray, bvh.nodes[left].box);
            right_enter, _, right_ok := ray_interval(ray, bvh.nodes[right].box);

            left_enter = smax(left_enter, 0);
            right_enter = smax(right_enter, 0);

            // The nearer child goes on top of the stack so that it is searched first.
            if left_ok && right_ok {
                if left_enter <= right_enter {
                    stack[top] = right;
                    entries[top] = right_enter;
                    stack[top + 1] = left;
                    entries[top + 1] = left_enter;
                } else {
                    stack[top] = left;
                    entries[top] = left_enter;
                    stack[top + 1] = right;
                    entries[top + 1] = right_enter;
                }

                top += 2;
            } else if left_ok {
                stack[top] = left;
                entries[top] = left_enter;
                top += 1;
            } else if right_ok {
                stack[top] = right;
                entries[top] = right_enter;
                top += 1;
            }
        }
    }

    return best_handle, ifx found then best else cast(B.T) 0, found;
}

#scope_file

// The largest `float32` not above `x`.
float32_at_most :: (x: $T) -> float32 {
    result := cast,no_check(float32) x;

    #if T == float64 {
        if cast(float64) result > x {
            // One step toward negative infinity; the steps go the other way below zero.
            bits := cast(*u32) *result;

            if result > 0 bits.* -= 1;
            else if result < 0 bits.* += 1;
            else bits.* = 0x8000_0001;
        }
    }

    return result;
}
