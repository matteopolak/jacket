// The scene graph: `Parent` links entities into trees, and `update_world_matrices` turns local
// transforms into world matrices, parents before children.

// Attaches `child` under `parent` (or detaches it when `parent` is NO_ENTITY). Refuses a cycle.
//
// ```jai
// world: World;
// defer free(*world);
// a := spawn_with(*world, Transform.{ position = Vec3.{ 1, 0, 0 } });
// b := spawn_with(*world, Transform.{ position = Vec3.{ 0, 1, 0 } });
// assert(set_parent(*world, b, a));
// assert(!set_parent(*world, a, b));
// update_world_matrices(*world);
// assert(world_position(*world, b) == Vec3.{ 1, 1, 0 });
// ```
set_parent :: (world: *World, child: Entity, parent: Entity) -> bool {
    if !is_valid(parent) {
        remove_component(world, child, Parent);
        return true;
    }

    if !alive(world, parent) || parent == child return false;

    // Walk up from the new parent; finding the child there would make a loop.
    at := parent;
    while is_valid(at) {
        if at == child return false;
        p := get(world, at, Parent);
        at = ifx p then p.entity else NO_ENTITY;
    }

    add(world, child, Parent.{ parent });

    return true;
}

// The entity's parent, or NO_ENTITY.
parent_of :: (world: *World, e: Entity) -> Entity {
    p := get(world, e, Parent);
    if !p || !alive(world, p.entity) return NO_ENTITY;
    return p.entity;
}

// The entity's children, in table order (temporary storage).
children_of :: (world: *World, e: Entity) -> [..] Entity {
    result: [..] Entity;
    result.allocator = temp;

    for view: query(world, .[Parent]) {
        parents := column(view, Parent);
        for child: entities(view) if parents[it_index].entity == e array_add(*result, child);
    }

    return result;
}

// How many ancestors the entity has.
depth_of :: (world: *World, e: Entity) -> s32 {
    depth: s32;
    at := parent_of(world, e);

    while is_valid(at) && depth < 1024 {
        depth += 1;
        at = parent_of(world, at);
    }

    return depth;
}

// Computes every entity's `World_Matrix` from its `Transform` and its parents'. Roots go first in
// one pass over their tables; children follow sorted by depth, so a parent is always done before
// its children. Adds `World_Matrix` to entities that have a `Transform` but none yet.
update_world_matrices :: (world: *World) {
    // Make sure every transformed entity has a matrix to write.
    missing: [..] Entity;
    missing.allocator = temp;
    for view: query(world, .[Transform], without = .[World_Matrix]) for entities(view) array_add(*missing, it);
    for missing add(world, it, World_Matrix.{});

    for view: query(world, .[Transform, World_Matrix], without = .[Parent]) {
        local := column(view, Transform);
        out := column(view, World_Matrix);

        for i: 0..view.count - 1 {
            out[i].transform = local[i];
            out[i].matrix = transform_matrix(local[i]);
        }

        count(.ENTITIES_UPDATED, view.count);
    }

    Child :: struct {
        depth: s32;
        entity: Entity;
    }

    children: [..] Child;
    children.allocator = temp;

    for view: query(world, .[Transform, World_Matrix, Parent]) {
        for e: entities(view) array_add(*children, .{ depth_of(world, e), e });
    }

    if !children.count return;

    // A stable sort by depth keeps table order inside each depth: deterministic.
    sort_by_depth(children);

    for children {
        local := get(world, it.entity, Transform);
        out := get(world, it.entity, World_Matrix);
        parent := parent_of(world, it.entity);
        parent_matrix := get(world, parent, World_Matrix);

        if parent_matrix out.transform = compose(parent_matrix.transform, local.*);
        else out.transform = local.*;

        out.matrix = transform_matrix(out.transform);
    }

    count(.ENTITIES_UPDATED, children.count);
}

// The entity's position in world space (from its last computed matrix).
world_position :: (world: *World, e: Entity) -> Vec3 {
    m := get(world, e, World_Matrix);
    if m return m.transform.position;

    t := get(world, e, Transform);
    if t return t.position;

    return .{};
}

// The entity's world transform (from its last computed matrix).
world_transform :: (world: *World, e: Entity) -> Transform {
    m := get(world, e, World_Matrix);
    if m return m.transform;

    t := get(world, e, Transform);
    if t return t.*;

    return .{};
}

// The entity's name, or "" if it has none.
name_of :: (world: *World, e: Entity) -> string {
    n := get(world, e, Name);
    if n return n.text;
    return "";
}

// The first entity with this name, or NO_ENTITY.
find_entity :: (world: *World, name: string) -> Entity {
    for view: query(world, .[Name]) {
        names := column(view, Name);
        for names if it.text == name return entities(view)[it_index];
    }

    return NO_ENTITY;
}

// Removes an entity and everything below it.
despawn_tree :: (world: *World, e: Entity) {
    for children_of(world, e) despawn_tree(world, it);
    despawn(world, e);
}

#scope_file

sort_by_depth :: (items: [] $T) {
    // Insertion sort is stable and the list is nearly sorted frame to frame.
    for i: 1..items.count - 1 {
        item := items[i];
        j := i - 1;

        while j >= 0 && items[j].depth > item.depth {
            items[j + 1] = items[j];
            j -= 1;
        }

        items[j + 1] = item;
    }
}
