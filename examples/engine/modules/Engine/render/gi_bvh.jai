// Bounding volume hierarchies for ray tracing in compute shaders: one per mesh (built once, in
// mesh space) and one over the instances (rebuilt whenever GI updates). Nodes are two vec4s: the
// box's min and the index of the first child or item, then the box's max and the item count
// (zero for an inner node, whose children are adjacent).

Bvh_Node :: struct {
    lo: Vec3;
    first: u32; // inner node: left child (the right one follows); leaf: first item
    hi: Vec3;
    count: u32; // items in a leaf, 0 for an inner node
}

#assert size_of(Bvh_Node) == 32;

BVH_LEAF_SIZE :: 4;
BVH_BINS :: 12;

// Builds a BVH over `boxes` (one per item), appending nodes to `nodes`. `order` receives the item
// indices in leaf order: leaves refer to ranges of it. Returns the root's index.
build_bvh :: (nodes: *[..] Bvh_Node, boxes: [] Aabb3, order: *[..] u32) -> u32 {
    base := order.count;

    for 0..boxes.count - 1 array_add(order, cast(u32) it);

    centroids := NewArray(boxes.count, Vec3,, temp);
    for boxes centroids[it_index] = center(it);

    root := cast(u32) nodes.count;

    array_add(nodes, .{});

    Task :: struct {
        node: u32;
        first: s64;
        count: s64;
    }

    stack: [..] Task;
    stack.allocator = temp;
    array_add(*stack, .{ root, base, boxes.count });

    while stack.count {
        task := pop(*stack);
        items := array_view(order.*, task.first, task.count);

        bounds: Aabb3;
        centroid_bounds: Aabb3;

        for items {
            bounds = merge(bounds, boxes[it]);
            centroid_bounds = merge(centroid_bounds, centroids[it]);
        }

        node := *nodes.*[task.node];
        node.lo = bounds.min;
        node.hi = bounds.max;

        if task.count <= BVH_LEAF_SIZE {
            node.first = cast(u32) task.first;
            node.count = cast(u32) task.count;
            continue;
        }

        // Binned surface-area heuristic over the widest centroid axis.
        extent := centroid_bounds.max - centroid_bounds.min;
        axis := 0;

        if extent.y > extent.x axis = 1;
        if extent.z > extent.e[axis] axis = 2;

        split := task.count / 2;

        if extent.e[axis] > 1.0e-9 {
            bin_bounds: [BVH_BINS] Aabb3;
            bin_counts: [BVH_BINS] s64;
            lo := centroid_bounds.min.e[axis];
            scale := BVH_BINS / extent.e[axis];

            bin_of :: (c: float) -> s64 #expand {
                return clamp(cast(s64) ((c - lo) * scale), 0, BVH_BINS - 1);
            }

            for items {
                b := bin_of(centroids[it].e[axis]);
                bin_counts[b] += 1;
                bin_bounds[b] = merge(bin_bounds[b], boxes[it]);
            }

            best_cost := FLOAT_MAX;
            best_bin := -1;

            for s: 1..BVH_BINS - 1 {
                left: Aabb3;
                right: Aabb3;
                left_count := 0;
                right_count := 0;

                for b: 0..s - 1 {
                    left = merge(left, bin_bounds[b]);
                    left_count += bin_counts[b];
                }

                for b: s..BVH_BINS - 1 {
                    right = merge(right, bin_bounds[b]);
                    right_count += bin_counts[b];
                }

                if !left_count || !right_count continue;

                cost := surface_area(left) * left_count + surface_area(right) * right_count;
                if cost < best_cost {
                    best_cost = cost;
                    best_bin = s;
                }
            }

            if best_bin > 0 {
                // Partition in place.
                i := 0;
                j := items.count - 1;

                while i <= j {
                    if bin_of(centroids[items[i]].e[axis]) < best_bin {
                        i += 1;
                    } else {
                        swap(*items[i], *items[j]);
                        j -= 1;
                    }
                }

                split = i;
            }
        }

        if split <= 0 || split >= task.count split = task.count / 2;

        left := cast(u32) nodes.count;

        array_add(nodes, .{});
        array_add(nodes, .{});
        nodes.*[task.node].first = left;
        nodes.*[task.node].count = 0;

        array_add(*stack, .{ left, task.first, split });
        array_add(*stack, .{ left + 1, task.first + split, task.count - split });
    }

    return root;
}

// The depth of a BVH, for checking the traversal stack is deep enough.
bvh_depth :: (nodes: [] Bvh_Node, root: u32) -> s64 {
    node := nodes[root];
    if node.count return 1;
    return 1 + max(bvh_depth(nodes, node.first), bvh_depth(nodes, node.first + 1));
}
