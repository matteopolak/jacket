// A tree that is edited after it is built: random sequences of inserts, deletes and moves must leave
// it structurally sound and answering every query like a scan over the live items, and the tree must
// stay shallow and cheap to search however the items arrive.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";
#import "Math";

// ---- Sequences of edits ----

OP_INSERT :: 0;
OP_DELETE :: 1;
OP_MOVE :: 2;
MAX_OPS :: 160;
HANDLES :: 36;

Ops :: struct {
    count: int;
    kind: [MAX_OPS] int;
    handle: [MAX_OPS] int;
    box: [MAX_OPS] Aabb3;
    probe: Aabb3;
    center: Vec3;
    radius: float32;
    ray: Ray3;
}

Ops2 :: struct {
    count: int;
    kind: [MAX_OPS] int;
    handle: [MAX_OPS] int;
    box: [MAX_OPS] Aabb2;
    probe: Aabb2;
    ray: Ray2;
}

between :: (rng: *Rng, low: float64, high: float64) -> float32 {
    return cast(float32) (low + (high - low) * rng_unit(rng));
}

random_point :: (rng: *Rng, extent: float64) -> Vec3 {
    return .{ between(rng, -extent, extent), between(rng, -extent, extent), between(rng, -extent, extent) };
}

random_box :: (rng: *Rng) -> Aabb3 {
    c := random_point(rng, 20);
    h := Vec3.{ between(rng, 0.05, 3), between(rng, 0.05, 3), between(rng, 0.05, 3) };
    return .{ c - h, c + h };
}

any_ops :: (rng: *Rng) -> Ops {
    ops: Ops;
    ops.count = 20 + cast(int) rng_below(rng, MAX_OPS - 19);

    for i: 0..ops.count - 1 {
        // Mostly inserts early and a mix of the three later, so the tree grows and churns.
        roll := rng_below(rng, 10);

        ops.kind[i] = ifx roll < 4 then OP_INSERT else ifx roll < 6 then OP_DELETE else OP_MOVE;
        ops.handle[i] = cast(int) rng_below(rng, HANDLES);
        ops.box[i] = random_box(rng);
    }

    ops.probe = random_box(rng);
    ops.probe.max += Vec3.{ 4, 4, 4 };
    ops.center = random_point(rng, 20);
    ops.radius = between(rng, 0.1, 12);
    ops.ray = .{ random_point(rng, 25), normalize_or(random_point(rng, 1), Vec3.Y) };

    return ops;
}

any_ops_2d :: (rng: *Rng) -> Ops2 {
    ops: Ops2;
    ops.count = 20 + cast(int) rng_below(rng, MAX_OPS - 19);

    for i: 0..ops.count - 1 {
        roll := rng_below(rng, 10);
        c := Vec2.{ between(rng, -20, 20), between(rng, -20, 20) };
        h := Vec2.{ between(rng, 0.05, 3), between(rng, 0.05, 3) };

        ops.kind[i] = ifx roll < 4 then OP_INSERT else ifx roll < 6 then OP_DELETE else OP_MOVE;
        ops.handle[i] = cast(int) rng_below(rng, HANDLES);
        ops.box[i] = .{ c - h, c + h };
    }

    c := Vec2.{ between(rng, -20, 20), between(rng, -20, 20) };

    ops.probe = .{ c - Vec2.{ 5, 3 }, c + Vec2.{ 4, 6 } };
    ops.ray = .{ Vec2.{ between(rng, -25, 25), between(rng, -25, 25) }, normalize_or(Vec2.{ between(rng, -1, 1), between(rng, -1, 1) }, Vec2.Y) };

    return ops;
}

// ---- The model: a plain list of the live items ----

Model :: struct(N: int, T: Type) {
    count: int;
    items: [HANDLES] Bvh_Item(N, T, int);
}

find :: (model: *Model($N, $T), handle: int) -> int {
    for 0..model.count - 1 if model.items[it].handle == handle return it;
    return -1;
}

apply :: (bvh: *Bvh($N, $T, int), model: *Model(N, T), kind: int, handle: int, box: Aabb(N, T)) -> string {
    at := find(model, handle);

    if kind == OP_INSERT {
        added := insert(bvh, handle, box);

        if added != (at < 0) return tprint("insert of % returned %", handle, added);

        if at < 0 {
            model.items[model.count] = .{ handle, box };
            model.count += 1;
        }
    } else if kind == OP_DELETE {
        removed := delete(bvh, handle);

        if removed != (at >= 0) return tprint("delete of % returned %", handle, removed);

        if at >= 0 {
            model.items[at] = model.items[model.count - 1];
            model.count -= 1;
        }
    } else {
        moved := move(bvh, handle, box);

        if moved != (at >= 0) return tprint("move of % returned %", handle, moved);

        if at >= 0 model.items[at].box = box;
    }

    return "";
}

// ---- Structure ----

// Walks the tree and says what is wrong with it, or returns an empty string: every link agrees,
// heights and boxes follow from the children, every item has one leaf, and no node is lost.
validate :: (bvh: *Bvh($N, $T, int)) -> string {
    if bvh.items.count == 0 {
        if bvh.root >= 0 return "empty tree with a root";
        return "";
    }

    if bvh.root < 0 return "no root";
    if bvh.nodes[bvh.root].parent != -1 return "root has a parent";

    stack: [..] s32;

    defer array_free(stack);
    array_add(*stack, bvh.root);

    leaves := 0;
    inner := 0;

    while stack.count > 0 {
        index := stack[stack.count - 1];

        stack.count -= 1;

        node := bvh.nodes[index];

        if node.left < 0 {
            leaves += 1;

            if node.height != 0 return tprint("leaf % has height %", index, node.height);
            if node.item < 0 || node.item >= bvh.items.count return tprint("leaf % has item %", index, node.item);
            if bvh.leaves[node.item] != index return tprint("item % does not point back to leaf %", node.item, index);
            if !(bvh.items[node.item].box == node.box) return tprint("leaf % box differs from its item", index);
            if !contains(bvh, bvh.items[node.item].handle) return tprint("handle of leaf % is unknown", index);
        } else {
            inner += 1;

            left := bvh.nodes[node.left];
            right := bvh.nodes[node.right];

            if left.parent != index || right.parent != index return tprint("children of % do not point back", index);
            if node.height != 1 + max(left.height, right.height) return tprint("node % has height %", index, node.height);
            if !(node.box == merge(left.box, right.box)) return tprint("node % box is not the union of its children", index);

            array_add(*stack, node.left);
            array_add(*stack, node.right);
        }
    }

    if leaves != bvh.items.count return tprint("% leaves for % items", leaves, bvh.items.count);
    if inner != leaves - 1 return tprint("% inner nodes for % leaves", inner, leaves);

    // Every node is either in the tree or free.
    free := 0;
    at := bvh.free;

    while at >= 0 {
        free += 1;
        at = bvh.nodes[at].parent;

        if free > bvh.nodes.count return "free list loops";
    }

    if leaves + inner + free != bvh.nodes.count return tprint("% nodes: % in use, % free", bvh.nodes.count, leaves + inner, free);

    return "";
}

sort_copy :: (found: [] int) -> [..] int {
    copy: [..] int;
    for found array_add(*copy, it);

    for i: 1..copy.count - 1 {
        j := i;

        while j > 0 && copy[j - 1] > copy[j] {
            t := copy[j];
            copy[j] = copy[j - 1];
            copy[j - 1] = t;
            j -= 1;
        }
    }

    return copy;
}

same_set :: (found: [] int, wanted: [] int) -> bool {
    a := sort_copy(found);
    b := sort_copy(wanted);

    defer array_free(a);
    defer array_free(b);
    if a.count != b.count return false;

    for a if it != b[it_index] return false;

    return true;
}

// Compares a box query with a scan of the model.
matches_scan :: (bvh: *Bvh($N, $T, int), model: *Model(N, T), probe: Aabb(N, T)) -> bool {
    found: [..] int;
    wanted: [..] int;

    defer array_free(found);
    defer array_free(wanted);
    query(bvh, probe, *found);

    for 0..model.count - 1 {
        if overlaps(probe, model.items[it].box) array_add(*wanted, model.items[it].handle);
    }

    return same_set(found, wanted);
}

nearest :: (model: *Model(3, float32), ray: Ray3) -> int, float32, bool {
    best := -1;
    best_distance: float32 = 0;

    for 0..model.count - 1 {
        hit, ok := raycast(ray, model.items[it].box);

        if ok && (best < 0 || hit.distance < best_distance) {
            best = model.items[it].handle;
            best_distance = hit.distance;
        }
    }

    return best, best_distance, best >= 0;
}

// ---- Random sequences ----

a_tree_stays_sound_and_exact_through_random_edits :: (ops: Ops) {
    bvh: Bvh(3, float32, int);
    model: Model(3, float32);

    defer deinit(*bvh);

    for i: 0..ops.count - 1 {
        failure := apply(*bvh, *model, ops.kind[i], ops.handle[i], ops.box[i]);

        expect(failure == "", failure);
        failure = validate(*bvh);
        expect(failure == "", tprint("after edit %: %", i, failure));

        if i % 7 == 0 expect(matches_scan(*bvh, *model, ops.probe), tprint("box query after edit %", i));
    }

    expect(bvh.items.count == model.count, tprint("count % vs %", bvh.items.count, model.count));
    expect(matches_scan(*bvh, *model, ops.probe), "box query");

    found: [..] int;
    wanted: [..] int;

    defer array_free(found);
    defer array_free(wanted);
    query_radius(*bvh, ops.center, ops.radius, *found);

    for 0..model.count - 1 {
        if overlaps(Sphere3.{ ops.center, ops.radius }, model.items[it].box) array_add(*wanted, model.items[it].handle);
    }

    expect(same_set(found, wanted), "radius query");

    for model.items {
        if it_index >= model.count break;
        expect(contains(*bvh, it.handle), "contains");
    }
} @test @property(400) @generate(any_ops)

a_tree_ray_cast_and_frustum_query_stay_exact_through_random_edits :: (ops: Ops) {
    bvh: Bvh(3, float32, int);
    model: Model(3, float32);

    defer deinit(*bvh);

    for i: 0..ops.count - 1 {
        failure := apply(*bvh, *model, ops.kind[i], ops.handle[i], ops.box[i]);
        expect(failure == "", failure);
    }

    handle, distance, found := raycast_boxes(*bvh, ops.ray);
    wanted, wanted_distance, wanted_found := nearest(*model, ops.ray);

    expect(found == wanted_found, tprint("found % wanted %", found, wanted_found));
    if found expect(abs(distance - wanted_distance) < 1.0e-4, tprint("distance % vs % (handles % %)", distance, wanted_distance, handle, wanted));

    view := look_at_rh(Mat4, ops.ray.origin, ops.ray.origin + ops.ray.direction, Vec3.Y);
    frustum := frustum_zo(Frustum, perspective_rh_zo(Mat4, PI / 2.5, 1.3, 0.5, 30) * view);

    in_view: [..] int;
    wanted_in_view: [..] int;

    defer array_free(in_view);
    defer array_free(wanted_in_view);
    query_frustum(*bvh, frustum, *in_view);

    for 0..model.count - 1 {
        if classify(frustum, model.items[it].box) != .OUTSIDE array_add(*wanted_in_view, model.items[it].handle);
    }

    expect(same_set(in_view, wanted_in_view), "frustum query");
} @test @property(300) @generate(any_ops)

a_two_dimensional_tree_stays_sound_and_exact_through_random_edits :: (ops: Ops2) {
    bvh: Bvh(2, float32, int);
    model: Model(2, float32);

    defer deinit(*bvh);

    for i: 0..ops.count - 1 {
        failure := apply(*bvh, *model, ops.kind[i], ops.handle[i], ops.box[i]);
        expect(failure == "", failure);
        failure = validate(*bvh);
        expect(failure == "", tprint("after edit %: %", i, failure));
    }

    expect(matches_scan(*bvh, *model, ops.probe), "box query");

    best := -1;
    best_distance: float32 = 0;

    for 0..model.count - 1 {
        hit, ok := raycast(ops.ray, model.items[it].box);

        if ok && (best < 0 || hit.distance < best_distance) {
            best = model.items[it].handle;
            best_distance = hit.distance;
        }
    }

    _, distance, found := raycast_boxes(*bvh, ops.ray);

    expect(found == (best >= 0), "ray found");
    if found expect(abs(distance - best_distance) < 1.0e-4, "ray distance");
} @test @property(300) @generate(any_ops_2d)

a_tree_built_first_then_edited_matches_a_scan :: (ops: Ops) {
    // Start from a built tree over some of the items, then edit it.
    bvh: Bvh(3, float32, int);
    model: Model(3, float32);
    start: [HANDLES] Bvh_Item(3, float32, int);
    count := 0;

    for i: 0..ops.count - 1 {
        if ops.handle[i] < HANDLES / 2 && find(*model, ops.handle[i]) < 0 {
            model.items[model.count] = .{ ops.handle[i], ops.box[i] };
            model.count += 1;
            start[count] = .{ ops.handle[i], ops.box[i] };
            count += 1;
        }
    }

    build(*bvh, array_view(start, 0, count));
    defer deinit(*bvh);
    expect(validate(*bvh) == "", "after build");

    for i: 0..ops.count - 1 {
        failure := apply(*bvh, *model, ops.kind[i], ops.handle[i], ops.box[i]);
        expect(failure == "", failure);
    }

    failure := validate(*bvh);

    expect(failure == "", failure);
    expect(matches_scan(*bvh, *model, ops.probe), "box query");

    rebuild(*bvh);
    expect(validate(*bvh) == "", "after rebuild");
    expect(matches_scan(*bvh, *model, ops.probe), "box query after rebuild");
} @test @property(300) @generate(any_ops)

// ---- Shape and cost ----

// How many levels the tree has below the root.
depth :: (bvh: *Bvh($N, $T, int)) -> int {
    if bvh.root < 0 return 0;
    return bvh.nodes[bvh.root].height;
}

log2_ceil :: (n: int) -> int {
    bits := 0;

    while (1 << bits) < n bits += 1;

    return bits;
}

items_along_a_line :: (count: int, reversed: bool) -> [..] Bvh_Item(3, float32, int) {
    items: [..] Bvh_Item(3, float32, int);

    for i: 0..count - 1 {
        x := cast(float32) ifx reversed then count - 1 - i else i;
        array_add(*items, .{ i, Aabb3.{ Vec3.{ x, 0, 0 }, Vec3.{ x + 0.8, 1, 1 } } });
    }

    return items;
}

inserting_items_in_sorted_order_keeps_the_tree_shallow :: () {
    for reversed: 0..1 {
        items := items_along_a_line(2000, reversed == 1);

        defer array_free(items);

        bvh: Bvh(3, float32, int);

        defer deinit(*bvh);

        for items expect(insert(*bvh, it.handle, it.box), "insert");

        failure := validate(*bvh);

        expect(failure == "", failure);

        // A balanced tree over 2000 leaves is 11 levels; rotations allow some slack.
        expect(depth(*bvh) <= 2 * log2_ceil(items.count), tprint("depth % for % items", depth(*bvh), items.count));

        found: [..] int;

        defer array_free(found);
        query(*bvh, Aabb3.{ Vec3.{ 100.5, 0, 0 }, Vec3.{ 102.5, 1, 1 } }, *found);
        expect(found.count == 3, tprint("found %", found.count));
    }
} @test

deleting_every_item_empties_the_tree_and_it_can_be_filled_again :: () {
    items := items_along_a_line(300, false);

    defer array_free(items);

    bvh: Bvh(3, float32, int);

    defer deinit(*bvh);

    for items insert(*bvh, it.handle, it.box);

    // Delete in an order unrelated to the insertion order.
    for i: 0..items.count - 1 {
        handle := (i * 7) % items.count;

        expect(delete(*bvh, handle), "delete");
        failure := validate(*bvh);
        expect(failure == "", tprint("after deleting %: %", handle, failure));
    }

    expect(bvh.items.count == 0 && bvh.root < 0, "empty");

    found: [..] int;

    defer array_free(found);
    query(*bvh, Aabb3.{ Vec3.{ -1000, -1000, -1000 }, Vec3.{ 1000, 1000, 1000 } }, *found);
    expect(found.count == 0, "nothing left");

    nodes_before := bvh.nodes.count;

    for items insert(*bvh, it.handle, it.box);

    // The freed nodes are reused rather than the node list growing.
    expect(bvh.nodes.count <= nodes_before, tprint("nodes % then %", nodes_before, bvh.nodes.count));
    expect(validate(*bvh) == "", "refilled");
} @test

moving_every_item_many_times_keeps_the_cost_near_a_fresh_tree :: () {
    rng := rng_seeded(7);
    count := 400;
    bvh: Bvh(3, float32, int);

    defer deinit(*bvh);

    boxes: [..] Aabb3;

    defer array_free(boxes);

    for 0..count - 1 {
        array_add(*boxes, random_box(*rng));
        insert(*bvh, it, boxes[it]);
    }

    for round: 0..9 {
        for 0..count - 1 {
            // A drift to a nearby place, as game objects do, and now and then a jump.
            shift := ifx rng_below(*rng, 10) == 0 then random_point(*rng, 20) else random_point(*rng, 2);
            boxes[it] = .{ boxes[it].min + shift, boxes[it].max + shift };
            expect(move(*bvh, it, boxes[it]), "move");
        }
    }

    failure := validate(*bvh);

    expect(failure == "", failure);

    edited := cost(*bvh);

    fresh: Bvh(3, float32, int);

    defer deinit(*fresh);

    items: [..] Bvh_Item(3, float32, int);

    defer array_free(items);

    for boxes array_add(*items, .{ it_index, it });

    build(*fresh, items);

    ratio := edited / cost(*fresh);

    // Measured about 1.6 here: stay within a small factor of a fresh build.
    expect(ratio < 2.5, tprint("cost % against a fresh tree's %: ratio %", edited, cost(*fresh), ratio));
    expect(depth(*bvh) <= 3 * log2_ceil(count), tprint("depth %", depth(*bvh)));
} @test

duplicate_and_missing_handles_are_refused :: () {
    bvh: Bvh(2, float32, int);

    defer deinit(*bvh);
    expect(!delete(*bvh, 1), "delete from a tree that was never built");
    expect(!move(*bvh, 1, Aabb2.{ Vec2.ZERO, Vec2.ONE }), "move in a tree that was never built");
    expect(insert(*bvh, 1, Aabb2.{ Vec2.ZERO, Vec2.ONE }), "insert");
    expect(!insert(*bvh, 1, Aabb2.{ Vec2.{ 5, 5 }, Vec2.{ 6, 6 } }), "duplicate insert");
    expect(bvh.items.count == 1 && bvh.items[0].box.max == Vec2.ONE, "the first box is kept");
} @test

an_empty_box_can_be_inserted_and_is_never_found :: () {
    bvh: Bvh(2, float32, int);

    defer deinit(*bvh);
    insert(*bvh, 1, Aabb2.{ Vec2.ZERO, Vec2.ONE });
    insert(*bvh, 2, Aabb2.{});
    insert(*bvh, 3, Aabb2.{ Vec2.{ 2, 2 }, Vec2.{ 3, 3 } });
    expect(validate(*bvh) == "", validate(*bvh));

    found: [..] int;

    defer array_free(found);
    query(*bvh, Aabb2.{ Vec2.{ -100, -100 }, Vec2.{ 100, 100 } }, *found);
    expect(same_set(found, int.[1, 3]), tprint("found %", found.count));

    expect(move(*bvh, 2, Aabb2.{ Vec2.{ 8, 8 }, Vec2.{ 9, 9 } }), "move into place");
    found.count = 0;
    query(*bvh, Aabb2.{ Vec2.{ 7, 7 }, Vec2.{ 10, 10 } }, *found);
    expect(found.count == 1 && found[0] == 2, "found after the move");
} @test

a_tree_of_float64_boxes_is_edited_like_one_of_float32 :: () {
    bvh: Bvh(3, float64, string);

    defer deinit(*bvh);
    expect(insert(*bvh, "a", DAabb3.{ DVec3.ZERO, DVec3.ONE }), "insert a");
    expect(insert(*bvh, "b", DAabb3.{ DVec3.{ 5, 0, 0 }, DVec3.{ 6, 1, 1 } }), "insert b");
    expect(move(*bvh, "a", DAabb3.{ DVec3.{ 9, 0, 0 }, DVec3.{ 10, 1, 1 } }), "move a");
    expect(delete(*bvh, "b"), "delete b");

    found: [..] string;

    defer array_free(found);
    query(*bvh, DAabb3.{ DVec3.{ 8, 0, 0 }, DVec3.{ 11, 1, 1 } }, *found);
    expect(found.count == 1 && found[0] == "a", "found");
} @test
