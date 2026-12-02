// The BVH: a binary tree of boxes over a fixed set of items, built with the surface area heuristic.

// ---- Build ----

// Builds the tree over `items`, copying them, with `allocator` as the allocator for everything it
// holds from now on (`context.allocator` by default). Handles must be unique. A tree that already
// holds items is freed first. `options` picks the split: see [Bvh_Options]. Call [deinit] to free the
// tree. Building takes about `n log n` steps.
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
// defer deinit(*bvh);
// assert(bvh.items.count == 3);
// ```
build :: (bvh: *$B/Bvh, items: [] Bvh_Item(B.N, B.T, B.Handle), options: Bvh_Options = .{}, allocator: Allocator = context.allocator) {
    if bvh.allocator.proc deinit(bvh);

    bvh.* = .{};
    bvh.allocator = allocator;
    push_allocator(allocator);

    array_reserve(*bvh.items, items.count);

    for items {
        slot, added := Hash_Map.entry(*bvh.slots, it.handle);
        assert(added, "Spatial: build needs unique handles");
        slot.* = bvh.items.count;
        array_add(*bvh.items, it);
    }

    if items.count == 0 return;

    leaf_size := smax(options.leaf_size, 1);
    bins := min(smax(options.bins, 0), MAX_BINS);

    stack: [..] Work;

    defer array_free(stack);

    array_add(*bvh.nodes, .{});
    array_add(*stack, Work.{ 0, 0, cast(s32) items.count, 0 });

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

        if work.count <= leaf_size || work.depth >= MAX_DEPTH {
            bvh.nodes[work.node].first = work.start;
            bvh.nodes[work.node].count = work.count;
            continue;
        }

        left_count := split_range(range, box, centers, bins);

        left := cast(s32) bvh.nodes.count;

        array_add(*bvh.nodes, .{});
        array_add(*bvh.nodes, .{});
        bvh.nodes[work.node].first = left;
        bvh.nodes[work.node].count = 0;

        array_add(*stack, Work.{ left + 1, work.start + cast(s32) left_count, work.count - cast(s32) left_count, work.depth + 1 });
        array_add(*stack, Work.{ left, work.start, cast(s32) left_count, work.depth + 1 });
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
// deinit(*bvh);
// assert(bvh.items.count == 0);
// ```
deinit :: (bvh: *$B/Bvh) {
    push_allocator(bvh.allocator);

    array_reset(*bvh.nodes);
    array_reset(*bvh.items);
    Hash_Map.deinit(*bvh.slots);
}

// Builds the tree again over the items it holds, with their current boxes. After many [move]s a
// tree that was only [refit] has loose boxes and slow queries; a rebuild gives it a fresh shape.
// The order of items, and so of results, may change.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } }]);
// defer deinit(*bvh);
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

// ---- Movement ----

// Gives the item a new box. The tree's boxes do not follow until [refit]: queries made in between
// can miss the item. Move every item that moved, then refit once. Returns false when `handle` is not
// in the tree.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } }]);
// defer deinit(*bvh);
// assert(move(*bvh, 1, Aabb2.{ min = Vec2.{ 9, 9 }, max = Vec2.{ 10, 10 } }));
// refit(*bvh);
// ```
move :: (bvh: *$B/Bvh, handle: B.Handle, box: Aabb(B.N, B.T)) -> bool {
    slot := Hash_Map.find(*bvh.slots, handle);
    if !slot return false;
    bvh.items[slot.*].box = box;
    return true;
}

// Recomputes every node's box from the items' current boxes, in one pass over the tree, which
// keeps its shape: cheap after movement, but the tree gets worse as items drift from where it was
// built. See [rebuild].
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[
//     .{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } },
//     .{ 2, Aabb2.{ min = Vec2.{ 4, 4 }, max = Vec2.{ 5, 5 } } },
// ], .{ leaf_size = 1 });
// defer deinit(*bvh);
// move(*bvh, 1, Aabb2.{ min = Vec2.{ 20, 20 }, max = Vec2.{ 21, 21 } });
// refit(*bvh);
// assert(bvh.nodes[0].box.max == Vec2.{ 21, 21 });
// ```
refit :: (bvh: *$B/Bvh) {
    // Children always come after their parent, so one pass from the end sees them first.
    i := bvh.nodes.count - 1;

    while i >= 0 {
        node := *bvh.nodes[i];
        node.box = .{};

        if node.count > 0 {
            for j: node.first..node.first + node.count - 1 node.box = merge(node.box, bvh.items[j].box);
        } else {
            node.box = merge(bvh.nodes[node.first].box, bvh.nodes[node.first + 1].box);
        }

        i -= 1;
    }
}

// Whether the tree holds `handle`.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } }]);
// defer deinit(*bvh);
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
// defer deinit(*bvh);
// found: [..] string;
// defer array_free(found);
// query(*bvh, Sphere3.{ center = Vec3.{ 3, 1, 0 }, radius = 2.5 }, *found);
// assert(found.count == 1 && found[0] == "tree");
// ```
query :: (bvh: *$B/Bvh, shape: $S, results: *[..] B.Handle) {
    if bvh.nodes.count == 0 return;

    stack: [MAX_DEPTH + 2] s32;
    top := 1;

    while top > 0 {
        top -= 1;
        node := bvh.nodes[stack[top]];
        if !overlaps(shape, node.box) continue;

        if node.count > 0 {
            for j: node.first..node.first + node.count - 1 {
                if overlaps(shape, bvh.items[j].box) array_add(results, bvh.items[j].handle);
            }
        } else {
            stack[top] = node.first + 1;
            stack[top + 1] = node.first;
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
// defer deinit(*bvh);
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
// defer deinit(*bvh);
// f := frustum_zo(Frustum, perspective_rh_zo(Mat4, radians(90.0), 1, 1, 100));
// found: [..] int;
// defer array_free(found);
// query_frustum(*bvh, f, *found);
// assert(found.count == 1 && found[0] == 1);
// ```
query_frustum :: (bvh: *$B/Bvh, frustum: $F/Frustum_Of, results: *[..] B.Handle) {
    if bvh.nodes.count == 0 return;

    stack: [MAX_DEPTH + 2] s32;
    inside: [MAX_DEPTH + 2] bool;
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

        if node.count > 0 {
            for j: node.first..node.first + node.count - 1 {
                if wholly || classify(frustum, bvh.items[j].box) != .OUTSIDE array_add(results, bvh.items[j].handle);
            }
        } else {
            stack[top] = node.first + 1;
            inside[top] = wholly;
            stack[top + 1] = node.first;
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
// defer deinit(*bvh);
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
// defer deinit(*bvh);
// ray := Ray3.{ origin = Vec3.ZERO, direction = Vec3.NEG_Z };
// handle, distance, found := raycast_boxes(*bvh, ray);
// assert(found && handle == 1 && distance == 2);
// ```
raycast_boxes :: (bvh: *$B/Bvh, ray: Ray(B.N, B.T), max_distance: B.T = Math.FLOAT32_INFINITY) -> B.Handle, B.T, bool {
    return search_ray(bvh, ray, null, null, max_distance);
}

#scope_module

MAX_DEPTH :: 48;
MAX_BINS :: 64;

Work :: struct {
    node: s32;
    start: s32;
    count: s32;
    depth: s32;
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

    if bvh.nodes.count == 0 || max_distance < 0 return best_handle, 0, false;

    stack: [MAX_DEPTH + 2] s32;
    entries: [MAX_DEPTH + 2] B.T;
    top := 0;

    enter, _, ok := ray_interval(ray, bvh.nodes[0].box);

    if !ok return best_handle, 0, false;

    stack[0] = 0;
    entries[0] = smax(enter, 0);
    top = 1;

    while top > 0 {
        top -= 1;
        if entries[top] > best continue;

        node := bvh.nodes[stack[top]];

        if node.count > 0 {
            for j: node.first..node.first + node.count - 1 {
                item := *bvh.items[j];
                item_enter, _, item_ok := ray_interval(ray, item.box);

                if !item_ok || smax(item_enter, 0) > best continue;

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
            }
        } else {
            left := node.first;
            right := node.first + 1;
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
