// Prefabs: an entity and its descendants saved as an asset, instantiated many times, with each
// instance free to differ.
//
// A prefab is a scene file (see scene_io.jai) holding one tree of entities, plus the id of its
// root. Every entity of the tree has a stable `source_id` that is also its scene id, so an entity
// of an instance can always be matched with the entity it came from. `instantiate_prefab` loads
// the tree and puts a `Prefab_Instance` component on every entity of it.
//
// Changing an instance makes an *override*: a component field, a component added or removed, or
// an entity deleted. Overrides are stored on the instance (in `Prefab_Instance.overrides`, saved
// with the scene) and found by comparing the instance with its prefab (`record_overrides`), which
// everything that writes entities as text (a scene, a copy, a prefab) does first. When
// the prefab changes (its file is reloaded, or it is saved again), `sync_prefab_instances` brings
// every instance up to date: everything the prefab sets is applied except what the instance
// overrides. Edits made to an instance since it was last in sync are recorded as overrides first,
// so they are not lost.
//
// - `apply_to_prefab` writes an instance into its prefab (the new base) and clears its overrides.
// - `revert_instance` clears an instance's overrides and puts it back to what the prefab says.
// - The root's `Transform` and `Parent` are the instance's own: placement is never synced.
// - `Parent` links between prefab entities follow the prefab; entities added to an instance that
//   are not in the prefab are left alone.
// - A prefab may contain instances of other prefabs. They stay instances of those prefabs (kept
//   up to date by them); the outer prefab does not add, move or remove them after instantiation.
// - Entity references in overridden fields are not supported (they are ids of the prefab).
//
// Prefab files are assets: `load_prefab` reads one, `poll_hot_reload` (and `enable_hot_reload`)
// reload it when the file changes, and the `prefabs` system then syncs the instances.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// lamp := spawn_with(*game.world, Transform.{}, Name.{ intern("lamp") }, Light.{ intensity = 2 });
// post := spawn_with(*game.world, Transform.{ position = Vec3.{ 0, 1, 0 } }, Name.{ intern("post") });
// set_parent(*game.world, post, lamp);
// prefab := save_prefab(game, lamp, "lamp.prefab", write_file = false);
// a := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 5, 0, 0 } });
// assert(entity_count(*game.world) == 4);
// assert(get(*game.world, a, Light).intensity == 2);
// ```

// A prefab asset: the text of its file.
Prefab :: struct {
    text: string; // JSON, owned by the asset
    previous: string; // the text before the last reload, for finding what instances changed
    previous_version: u32; // the asset version `previous` had
}

// A handle to a prefab asset.
Prefab_Handle :: Handle(Prefab);

// Releases a prefab's text.
release_asset :: (prefab: *Prefab) {
    if prefab.text.count Basic.free(prefab.text.data,, context.default_allocator);
    if prefab.previous.count Basic.free(prefab.previous.data,, context.default_allocator);
    prefab.* = .{};
}

// On every entity that came from a prefab: which prefab, which of its entities this is, and the
// root of the instance (the root points at itself).
//
// ```jai
// instance := Prefab_Instance.{ prefab = "lamp.prefab", source_id = 1 };
// assert(instance.overrides.count == 0);
// ```
Prefab_Instance :: struct {
    prefab: string; // the prefab asset's name (its path)
    source_id: s32; // the entity's id inside the prefab
    root: Entity;
    overrides: string; // what this entity changes, as JSON (see `record_overrides`); "" for nothing
    applied: u32; @hidden // the prefab version the instance was last in sync with
}

// The prefab asset with this name (its path), or an empty handle.
find_prefab :: (game: *Game, name: string) -> Prefab_Handle {
    return find(*game.assets.prefabs, name);
}

// Reads a prefab file (relative to the asset root). Loading a file again replaces the prefab's
// text in place; instances catch up in the next frame. Returns an empty handle if the file cannot
// be read.
load_prefab :: (game: *Game, path: string) -> Prefab_Handle {
    return load_prefab(*game.assets, path);
}

// `load_prefab` for a bare set of assets.
load_prefab :: (assets: *Assets, path: string) -> Prefab_Handle {
    full := resolve_asset_path(assets, path);
    modified, found := game_file_info(full);

    if !found {
        log("prefab '%' not found", full, level = .WARNING);
        return .{};
    }

    text, ok := read_game_file(full);
    if !ok {
        log("cannot read prefab '%'", full, level = .WARNING);
        return .{};
    }

    defer Basic.free(text.data);

    return store_prefab(assets, path, text, path, modified);
}

// Adds a prefab from text, with no file behind it (tests, generated content). A prefab of that
// name is replaced.
add_prefab :: (game: *Game, name: string, text: string) -> Prefab_Handle {
    return store_prefab(*game.assets, name, text, "", .{});
}

// Saves `root` and everything below it as the prefab `path` (relative to the asset root; with
// `write_file = false` nothing is written and the prefab only lives in memory). The entities
// become an instance of the prefab: entities without a `Prefab_Instance` get one. If the prefab
// exists, it is replaced and its other instances update. Returns the prefab, or an empty handle
// if the file cannot be written (an old file is then as it was).
save_prefab :: (game: *Game, root: Entity, path: string, write_file := true) -> Prefab_Handle {
    world := *game.world;
    if !alive(world, root) return .{};

    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);

    // Instances of other prefabs keep their changes in the file.
    record_all_overrides(world, *game.assets, root);

    name := intern(path);
    members := subtree(world, root);

    make_members(world, members, root, name);

    old := find(*game.assets.prefabs, name);
    old_text := ifx is_valid(old) then get(*game.assets.prefabs, old).text else "";
    text := prefab_text(game, root, name, old_text);

    modified: Apollo_Time;

    if write_file {
        full := resolve_asset_path(*game.assets, path);
        if !write_game_file(full, text) {
            log("cannot write prefab '%'", full, level = .WARNING);
            return .{};
        }

        modified, _, _ = File_Utilities.file_modtime_and_size(full);
    }

    handle := store_prefab(*game.assets, name, text, ifx write_file then path else "", modified);

    // The saved entities are the base now: nothing differs from it.
    version := version(*game.assets.prefabs, handle);

    for members {
        member := get(world, it, Prefab_Instance);
        if member && member.prefab == name {
            member.overrides = "";
            member.applied = version;
        }
    }

    return handle;
}

// Makes an instance of a prefab: its entities, under `parent` if one is given, with the root at
// `transform` (or where the prefab has it). Returns the root, or NO_ENTITY if the prefab is gone
// or unreadable.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// prefab := add_prefab(game, "box", "{\"format\":\"jacket-scene\",\"root\":1,\"entities\":[{\"id\":1,\"components\":{\"Transform\":{}}}]}");
// e := instantiate_prefab(game, prefab, Transform.{ position = Vec3.{ 1, 2, 3 } });
// assert(get(*game.world, e, Transform).position == Vec3.{ 1, 2, 3 });
// assert(get(*game.world, e, Prefab_Instance).source_id == 1);
// ```
instantiate_prefab :: (game: *Game, prefab: Prefab_Handle, transform: Transform, parent := NO_ENTITY) -> Entity {
    return instantiate(game, prefab, parent, *transform);
}

// `instantiate_prefab` with the transform the prefab has.
instantiate_prefab :: (game: *Game, prefab: Prefab_Handle, parent := NO_ENTITY) -> Entity {
    return instantiate(game, prefab, parent, null);
}

// The root of the instance an entity belongs to, or NO_ENTITY if it is not part of one.
prefab_root :: (world: *World, e: Entity) -> Entity {
    member := get(world, e, Prefab_Instance);
    if !member || !alive(world, member.root) return NO_ENTITY;
    return member.root;
}

// How many overrides an instance has, counting its root and every entity below that belongs to it
// (changed fields, added and removed components, deleted entities).
override_count :: (world: *World, root: Entity) -> s64 {
    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);

    total: s64;

    for e: instance_members(world, root) {
        member := get(world, e, Prefab_Instance);
        if !member || !member.overrides.count continue;

        tree, ok := parse_tree(member.overrides);
        if !ok continue;

        for kind: string.["set", "add", "remove", "deleted"] {
            part := child(*tree, kind);
            if !part continue;

            if kind == "set" {
                for *component: part.members total += Json.count(*component.value);
            } else {
                total += Json.count(part);
            }
        }
    }

    return total;
}

// Compares an instance with its prefab and stores the differences on its entities as overrides,
// replacing what was stored. Returns how many differences there are. Fails (returns -1) if the
// entity is not the root of an instance, the prefab is gone, or the instance is out of date with
// the prefab and the older text is gone too.
record_overrides :: (game: *Game, root: Entity) -> s64 {
    world := *game.world;
    member := get(world, root, Prefab_Instance);

    if !member || member.root != root return -1;

    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);

    base, ok := base_tree(*game.assets, member.prefab, member.applied);
    if !ok return -1;

    diff_instance(world, *game.assets, root, saved_entities(world, root), member.prefab, *base);

    return override_count(world, root);
}

// Writes an instance into its prefab: the prefab becomes what the instance is (overrides included),
// and every other instance follows. The instance has no overrides afterwards. Returns false if the
// entity is not an instance root or the prefab file cannot be written.
apply_to_prefab :: (game: *Game, root: Entity) -> bool {
    world := *game.world;
    member := get(world, root, Prefab_Instance);

    if !member || member.root != root return false;

    name := member.prefab;
    handle := find(*game.assets.prefabs, name);
    source := ifx is_valid(handle) then game.assets.prefabs.sources[handle.index].path else "";

    saved := save_prefab(game, root, name, write_file = source.count > 0);

    if !is_valid(saved) return false;

    sync_prefab_instances(game, saved);

    return true;
}

// Puts an instance back to what its prefab says: clears its overrides, restores deleted entities
// and removed components. The root keeps its own transform and parent.
revert_instance :: (game: *Game, root: Entity) -> bool {
    world := *game.world;
    member := get(world, root, Prefab_Instance);

    if !member || member.root != root return false;

    name := member.prefab;

    // Edits not recorded yet count too: record them, so what was added is known and can go.
    record_overrides(game, root);

    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);

    for e: instance_members(world, root) {
        entry := get(world, e, Prefab_Instance);
        if !entry continue;

        tree, ok := parse_tree(entry.overrides);
        added := ifx ok then child(*tree, "add") else null;

        if added for *component: added.members {
            info := find_component(component.key);
            if info remove_raw(world, e, info.id);
        }

        // Removing a component moves the entity: look the membership up again.
        get(world, e, Prefab_Instance).overrides = "";
    }

    handle := find(*game.assets.prefabs, name);
    if !is_valid(handle) return false;

    sync_roots(game, handle, root);

    return true;
}

// Brings every instance of a prefab that is behind it up to date. Returns how many instances
// changed. The `prefabs` system calls this when a prefab's version moves; call it yourself to
// update at once.
sync_prefab_instances :: (game: *Game, prefab: Prefab_Handle) -> s64 {
    return sync_roots(game, prefab, NO_ENTITY);
}

// The system: syncs the instances of prefabs that changed. Added by `create_game`.
run_prefabs :: (game: *Game) {
    world := *game.world;
    pool := *game.assets.prefabs;

    if !pool.live return;

    stale: [..] Prefab_Handle;
    stale.allocator = temp;

    for view: query(world, .[Prefab_Instance]) {
        members := column(view, Prefab_Instance);
        ids := entities(view);

        for member, i: members {
            if member.root != ids[i] continue;

            handle := find(pool, member.prefab);
            if !is_valid(handle) || member.applied == version(pool, handle) continue;

            known := false;
            for stale if it == handle known = true;
            if !known array_add(*stale, handle);
        }
    }

    for stale sync_prefab_instances(game, it);
}

#scope_module

// `record_overrides` for every instance, or for those that `within` is part of or holds, so that text written from the
// entities has what they changed. Instances that cannot be compared with their prefab keep what was recorded.
record_all_overrides :: (world: *World, assets: *Assets, within := NO_ENTITY) {
    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);

    around := ifx is_valid(within) then prefab_root(world, within) else NO_ENTITY;
    roots: [..] Entity;
    roots.allocator = temp;

    for view: query(world, .[Prefab_Instance]) {
        for member, i: column(view, Prefab_Instance) {
            e := entities(view)[i];
            if member.root != e || has(world, e, Editor_Only) continue; // not written
            if is_valid(within) && e != around && !is_under(world, e, within) continue;

            array_add(*roots, e);
        }
    }

    if !roots.count return;

    // The entities of each instance, found in one pass over the world: an entity is part of every root above it.
    root_of := NewArray(world.records.count, s64,, temp);
    saved := NewArray(roots.count, [..] Entity,, temp);

    for *root_of it.* = -1;
    for roots root_of[it.index] = it_index;
    for *saved it.allocator = temp;

    for e: saved_entities(world) {
        at := e;
        steps := 0;

        while is_valid(at) && steps <= world.alive_count {
            if root_of[at.index] >= 0 array_add(*saved[root_of[at.index]], e);
            at = parent_of(world, at);
            steps += 1;
        }
    }

    // Instances of one prefab are compared with the same tree.
    Base :: struct {
        prefab: string;
        applied: u32;
        tree: Value;
        ok: bool;
    }

    bases: [..] Base;
    bases.allocator = temp;

    for root, root_index: roots {
        member := get(world, root, Prefab_Instance);
        base: *Base;

        for *bases if it.prefab == member.prefab && it.applied == member.applied base = it;

        if !base {
            tree, ok := base_tree(assets, member.prefab, member.applied);
            array_add(*bases, .{ member.prefab, member.applied, tree, ok });
            base = *bases[bases.count - 1];
        }

        if !base.ok continue;

        instance_mark := get_temporary_storage_mark();

        defer set_temporary_storage_mark(instance_mark);

        diff_instance(world, assets, root, saved[root_index], member.prefab, *base.tree);
    }
}

// Replaces or adds the prefab `name`. The old text is kept as `previous`, for finding what
// instances changed since they were in sync.
store_prefab :: (assets: *Assets, name: string, text: string, path: string, modified: Apollo_Time) -> Prefab_Handle {
    pool := *assets.prefabs;
    copy := copy_string(text,, context.default_allocator);
    existing := find(pool, name);

    if is_valid(existing) {
        item := get(pool, existing);
        if item.previous.count Basic.free(item.previous.data,, context.default_allocator);

        item.previous = item.text;
        item.previous_version = version(pool, existing);
        item.text = copy;
        touch(pool, existing);
        pool.sources[existing.index] = .{ intern(path), modified };

        return existing;
    }

    handle := add(pool, .{ text = copy }, name);
    pool.sources[handle.index] = .{ intern(path), modified };

    return handle;
}

#scope_file

Basic :: #import "Basic";
File_Utilities :: #import "File_Utilities";
Json :: #import "Extensions/Json";
Sort :: #import "Sort";
#import "String";

Value :: Json.Json_Value;

// The file text of the tree under `root`, as prefab `name` (in temporary storage). The root keeps
// the transform the prefab had in `old_text`: where an instance stands is its own business.
prefab_text :: (game: *Game, root: Entity, name: string, old_text: string) -> string {
    world := *game.world;

    push_allocator(temp);

    old_root: Value;
    has_old_root := false;

    if old_text.count {
        old_tree, ok := parse_tree(old_text);
        if ok old_root, has_old_root = root_item(*old_tree);
    }

    saved := saved_entities(world, root);
    tree := scene_subtree(world, *game.assets, saved, name);
    list := child(*tree, "entities");

    root_id: s64 = -1;

    for *item, i: list.items {
        components := child(item, "components");
        member := get(world, saved[i], Prefab_Instance);

        // An entity's own membership is not part of the file.
        if member && member.prefab == name Json.erase(components, "Prefab_Instance");

        if saved[i] == root {
            root_id = member_id(item);
            Json.erase(components, "Parent");
            old_transform := child(child(*old_root, "components"), "Transform");
            if has_old_root && old_transform Json.set(components, "Transform", copy_value(old_transform));
        }
    }

    Json.set(*tree, "root", Json.json_int(root_id));

    return Json.to_json(tree, pretty = true);
}

// The tree of a text, in temporary storage. False if it is not JSON.
parse_tree :: (text: string) -> Value, bool {
    push_allocator(temp);
    tree, error := Json.from_json(Value, text);
    return tree, error.kind == .NONE;
}

// A copy of a JSON value, in temporary storage.
copy_value :: (value: *Value) -> Value {
    push_allocator(temp);
    text := Json.to_json(value.*);
    copy := Json.from_json(Value, text);
    return copy;
}

// A JSON value as text, in temporary storage (equal values give equal text).
text_of :: (value: *Value) -> string {
    push_allocator(temp);
    return Json.to_json(value.*);
}

// A member of an object, or null (also for a null object).
child :: (object: *Value, key: string) -> *Value {
    if !object return null;
    return Json.get(object, key);
}

// A member that is an integer.
child_int :: (object: *Value, key: string) -> s64, bool {
    member := child(object, key);
    if !member return 0, false;
    return Json.as_s64(member);
}

member_id :: (item: *Value) -> s64 {
    id, ok := child_int(item, "id");
    return ifx ok then id else -1;
}

// The item of the root entity of a prefab tree.
root_item :: (tree: *Value) -> Value, bool {
    list := child(tree, "entities");
    if !list || list.kind != .ARRAY return .{}, false;

    root, ok := child_int(tree, "root");

    for *list.items {
        if (ok && member_id(it) == root) || (!ok && it_index == 0) return it.*, true;
    }

    return .{}, false;
}

// The entity and everything below it, parents before children (temporary storage).
subtree :: (world: *World, root: Entity) -> [..] Entity {
    list: [..] Entity;
    list.allocator = temp;
    array_add(*list, root);

    i := 0;
    while i < list.count {
        for child: children_of(world, list[i]) array_add(*list, child);
        i += 1;
    }

    return list;
}

// Makes `members` the entities of prefab `name`: those that belong to no prefab get new source ids, and so do copies
// made inside an instance, which have the id of what they were copied from. The first to have an id keeps it.
make_members :: (world: *World, members: [] Entity, root: Entity, name: string) {
    next: s32 = 1;

    for members {
        member := get(world, it, Prefab_Instance);
        if member && member.prefab == name next = max(next, member.source_id + 1);
    }

    seen := NewArray(next, bool,, temp);

    for members {
        member := get(world, it, Prefab_Instance);

        if !member {
            add(world, it, Prefab_Instance.{ prefab = name, source_id = next, root = root });
            next += 1;
        } else if member.prefab == name {
            member.root = root;

            if member.source_id < 0 || seen[member.source_id] {
                member.source_id = next;
                next += 1;
            } else {
                seen[member.source_id] = true;
            }
        }
    }
}

// The entities of an instance that belong to its prefab, root first.
instance_members :: (world: *World, root: Entity) -> [..] Entity {
    list: [..] Entity;
    list.allocator = temp;
    name := get(world, root, Prefab_Instance).prefab;

    for view: query(world, .[Prefab_Instance]) {
        members := column(view, Prefab_Instance);
        for member, i: members {
            if member.root == root && member.prefab == name array_add(*list, entities(view)[i]);
        }
    }

    // The root first, the rest in entity order.
    Sort.quick_sort(list, (a: Entity, b: Entity) -> s64 {
        return cast(s64) a.index - cast(s64) b.index;
    });

    for list if it == root {
        list[it_index] = list[0];
        list[0] = root;
        break;
    }

    return list;
}

instantiate :: (game: *Game, handle: Prefab_Handle, parent: Entity, transform: *Transform) -> Entity {
    world := *game.world;

    init_if_needed(world);
    prefab := get(*game.assets.prefabs, handle);
    if !prefab return NO_ENTITY;

    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);

    tree, ok := parse_tree(prefab.text);
    if !ok {
        log("prefab '%' is not valid JSON", name_of(*game.assets.prefabs, handle), level = .WARNING);
        return NO_ENTITY;
    }

    result := load_scene_value(world, *game.assets, *tree, NO_ENTITY);
    if !result.ok {
        log("prefab '%': %", name_of(*game.assets.prefabs, handle), result.error, level = .WARNING);
        return NO_ENTITY;
    }

    list := child(*tree, "entities");
    root_id, has_root := child_int(*tree, "root");
    root := ifx result.entities.count then result.entities[0] else NO_ENTITY;

    for *item, i: list.items {
        if has_root && member_id(item) == root_id root = result.entities[i];
    }

    name := name_of(*game.assets.prefabs, handle);
    version := version(*game.assets.prefabs, handle);

    for *item, i: list.items {
        e := result.entities[i];

        // A nested prefab's entities already belong to it.
        if has(world, e, Prefab_Instance) continue;
        add(world, e, Prefab_Instance.{ prefab = name, source_id = cast(s32) member_id(item), root = root, applied = version });
    }

    remove_component(world, root, Parent);
    if transform add(world, root, transform.*);
    if is_valid(parent) set_parent(world, root, parent);

    return root;
}

// What the instance should be compared against: the prefab's text if the instance is in sync
// with it, the text before its last reload if the instance is one version behind.
base_text :: (assets: *Assets, handle: Prefab_Handle, prefab: *Prefab, applied: u32) -> string, bool {
    if applied == version(*assets.prefabs, handle) return prefab.text, true;
    if prefab.previous.count && applied == prefab.previous_version return prefab.previous, true;
    return "", false;
}

// The tree an instance of the prefab `name` that was in sync with version `applied` is compared against, for
// `diff_instance` (in temporary storage). False if the prefab or that version of it is gone.
base_tree :: (assets: *Assets, name: string, applied: u32) -> Value, bool {
    handle := find(*assets.prefabs, name);
    prefab := get(*assets.prefabs, handle);

    if !prefab return .{}, false;

    text, found := base_text(assets, handle, prefab, applied);
    if !found return .{}, false;

    tree, ok := parse_tree(text);
    if ok normalize_tree(assets, *tree);

    return tree, ok;
}

// Writes every component of a prefab tree the way a scene would: a file made by hand or by an older program leaves
// fields out and spells numbers its own way, and neither is something an instance changed.
normalize_tree :: (assets: *Assets, tree: *Value) {
    push_allocator(temp);

    list := child(tree, "entities");
    if !list return;

    for *item: list.items {
        components := child(item, "components");
        if !components continue;

        for *component: components.members {
            info := find_component(component.key);
            if info component.value = normal_component(assets, info, *component.value);
        }
    }
}

// Top-level members of components that are the instance's own, never compared or synced.
is_own :: (component: string, is_root: bool) -> bool {
    if component == "Prefab_Instance" || component == "Parent" return true;
    return is_root && component == "Transform";
}

// Finds what an instance changed against `base` (a prefab tree, normalized) and stores it on its entities. `saved` has
// the root and everything below it (see `saved_entities`).
diff_instance :: (world: *World, assets: *Assets, root: Entity, saved: [] Entity, name: string, base: *Value) {
    push_allocator(temp);

    now := scene_subtree(world, assets, saved, name);
    now_list := child(*now, "entities");
    base_list := child(base, "entities");

    if !now_list || !base_list return;

    present: [..] s64;
    present.allocator = temp;
    deleted := Json.json_array();

    for *item, i: now_list.items {
        id := member_id(item);
        if id >= PREFAB_FOREIGN_ID continue;

        array_add(*present, id);

        base_item: *Value;
        for *candidate: base_list.items if member_id(candidate) == id base_item = candidate;

        e := saved[i];
        member := get(world, e, Prefab_Instance);

        if !base_item || !member continue;

        overrides := diff_components(child(item, "components"), child(base_item, "components"), e == root);

        member.overrides = ifx overrides.kind == .OBJECT then intern(text_of(*overrides)) else "";
    }

    // Entities of the prefab the instance no longer has.
    for *candidate: base_list.items {
        id := member_id(candidate);

        if is_nested_item(candidate) continue;

        known := false;
        for present if it == id known = true;
        if !known Json.push(*deleted, Json.json_int(id));
    }

    member := get(world, root, Prefab_Instance);

    if deleted.items.count {
        overrides := Json.json_object();

        if member.overrides.count {
            parsed, parsed_ok := parse_tree(member.overrides);
            if parsed_ok && parsed.kind == .OBJECT overrides = parsed;
        }

        Json.set(*overrides, "deleted", deleted);
        member.overrides = intern(text_of(*overrides));
    }
}

// The overrides of one entity: an object with "set" (field values by component), "add" (whole
// components) and "remove" (names), or null when nothing differs.
diff_components :: (now: *Value, base: *Value, is_root: bool) -> Value {
    set_part := Json.json_object();
    add_part := Json.json_object();
    remove_part := Json.json_array();

    if now && base {
        for *member: now.members {
            if is_own(member.key, is_root) continue;

            base_component := child(base, member.key);
            if !base_component {
                Json.set(*add_part, member.key, copy_value(*member.value));
                continue;
            }

            if member.value.kind != .OBJECT || base_component.kind != .OBJECT continue;

            fields := Json.json_object();

            for *field: member.value.members {
                other := child(base_component, field.key);
                if !other || text_of(*field.value) != text_of(other) Json.set(*fields, field.key, copy_value(*field.value));
            }

            if fields.members.count Json.set(*set_part, member.key, fields);
        }

        for *member: base.members {
            if is_own(member.key, is_root) continue;
            if !find_component(member.key) continue; // skipped when the prefab was loaded, not removed
            if !child(now, member.key) Json.push(*remove_part, Json.json_string(member.key));
        }
    }

    result := Json.json_object();
    if set_part.members.count Json.set(*result, "set", set_part);
    if add_part.members.count Json.set(*result, "add", add_part);
    if remove_part.items.count Json.set(*result, "remove", remove_part);

    if !result.members.count return .{};

    return result;
}

// Syncs the instances of a prefab (all, or just `only`'s). Returns how many were changed.
sync_roots :: (game: *Game, handle: Prefab_Handle, only: Entity) -> s64 {
    world := *game.world;
    prefab := get(*game.assets.prefabs, handle);

    if !prefab return 0;

    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);

    version := version(*game.assets.prefabs, handle);
    name := name_of(*game.assets.prefabs, handle);

    base, ok := parse_tree(prefab.text);

    if !ok return 0;

    // The tree the instances were last in sync with, to tell their edits from the prefab's.
    old: Value;
    has_old := false;

    if prefab.previous.count old, has_old = parse_tree(prefab.previous);

    old_base, has_old_base := base_tree(*game.assets, name, prefab.previous_version);

    roots: [..] Entity;
    roots.allocator = temp;

    for view: query(world, .[Prefab_Instance]) {
        members := column(view, Prefab_Instance);
        for member, i: members {
            e := entities(view)[i];
            if member.root != e || member.prefab != name continue;
            if is_valid(only) && e != only continue;
            if !is_valid(only) && member.applied == version continue;

            array_add(*roots, e);
        }
    }

    changed: s64;

    for root: roots {
        applied := get(world, root, Prefab_Instance).applied;

        if has_old_base && applied == prefab.previous_version && applied != 0 {
            diff_instance(world, *game.assets, root, saved_entities(world, root), name, *old_base);
        }

        sync_instance(game, root, name, *base, ifx has_old then *old else null, version);
        changed += 1;
    }

    return changed;
}

// Applies a prefab tree to one instance, keeping its overrides.
sync_instance :: (game: *Game, root: Entity, name: string, base: *Value, old: *Value, version: u32) {
    world := *game.world;

    init_if_needed(world);
    push_allocator(temp);

    list := child(base, "entities");
    if !list return;

    // Which entity of the instance is which source id.
    max_id: s64 = 0;

    for *item: list.items max_id = max(max_id, member_id(item));

    ids := NewArray(max_id + 1, Entity);
    members := instance_members(world, root);

    for members {
        member := get(world, it, Prefab_Instance);
        if member.source_id >= 0 && member.source_id <= max_id ids[member.source_id] = it;
    }

    spawn_new_members(world, root, name, list, ids);
    despawn_dropped_members(world, root, list, members);

    // Components, with each entity's overrides on top.
    for *item: list.items {
        e := ids[member_id(item)];

        if !is_valid(e) || !alive(world, e) || is_nested_item(item) continue;
        sync_member_components(world, *game.assets, root, e, item, old, ids);
    }

    // The tree: entities follow the parents the prefab gives them.
    for *item: list.items {
        e := ids[member_id(item)];

        if !is_valid(e) || !alive(world, e) || e == root || is_nested_item(item) continue;

        parent_value := child(child(child(item, "components"), "Parent"), "entity");
        if !parent_value continue;

        parent_id, ok := Json.as_s64(parent_value);
        if ok && parent_id >= 0 && parent_id <= max_id && is_valid(ids[parent_id]) set_parent(world, e, ids[parent_id]);
    }

    for instance_members(world, root) {
        member := get(world, it, Prefab_Instance);
        member.applied = version;
    }
}

// Spawns the entities that are new in the prefab, unless the instance deleted them, and records them in `ids`.
spawn_new_members :: (world: *World, root: Entity, name: string, list: *Value, ids: [] Entity) {
    removed := removed_ids(world, root);

    for *item: list.items {
        id := member_id(item);
        if is_valid(ids[id]) || is_nested_item(item) continue;

        skip := false;
        for removed if it == id skip = true;
        if skip continue;

        e := spawn(world);

        add(world, e, Prefab_Instance.{ prefab = name, source_id = cast(s32) id, root = root });
        ids[id] = e;
    }
}

// Despawns the members the prefab no longer has; their children that are not members move to the root.
despawn_dropped_members :: (world: *World, root: Entity, list: *Value, members: [] Entity) {
    for members {
        member := get(world, it, Prefab_Instance);
        in_prefab := false;

        for *item: list.items if member_id(item) == member.source_id in_prefab = true;
        if in_prefab || it == root continue;

        for child: children_of(world, it) {
            if !has(world, child, Prefab_Instance) || get(world, child, Prefab_Instance).root != root set_parent(world, child, root);
        }

        despawn(world, it);
    }
}

// Applies one prefab item's components to its entity `e`, with the entity's overrides on top, and
// removes the components the prefab used to have (in `old`) and no longer has.
sync_member_components :: (world: *World, assets: *Assets, root: Entity, e: Entity, item: *Value, old: *Value, ids: [] Entity) {
    is_root := e == root;
    member := get(world, e, Prefab_Instance);
    overrides: Value;
    has_overrides := false;

    if member.overrides.count overrides, has_overrides = parse_tree(member.overrides);

    components := child(item, "components");
    if components for *component: components.members {
        if is_own(component.key, is_root) continue;
        if has_overrides && contains_name(child(*overrides, "remove"), component.key) continue;

        info := find_component(component.key);
        if !info continue;

        value := copy_value(*component.value);
        changes := ifx has_overrides then child(child(*overrides, "set"), component.key) else null;

        if changes && value.kind == .OBJECT {
            for *field: changes.members Json.set(*value, field.key, copy_value(*field.value));
        }

        patch_component(world, assets, e, info, *value, ids);
    }

    // Components the user added to the instance.
    added := ifx has_overrides then child(*overrides, "add") else null;
    if added for *component: added.members {
        info := find_component(component.key);
        if info patch_component(world, assets, e, info, *component.value, ids);
    }

    // Components the prefab used to have and no longer has.
    old_item := ifx old then find_item(old, member_id(item)) else null;
    old_components := ifx old_item then child(old_item, "components") else null;

    if old_components for *component: old_components.members {
        if is_own(component.key, is_root) || (components && child(components, component.key)) continue;
        if added && child(added, component.key) continue;

        info := find_component(component.key);
        if info remove_raw(world, e, info.id);
    }
}

// The source ids of entities the instance has deleted (kept on the root).
removed_ids :: (world: *World, root: Entity) -> [..] s64 {
    result: [..] s64;
    result.allocator = temp;

    member := get(world, root, Prefab_Instance);
    if !member.overrides.count return result;

    tree, ok := parse_tree(member.overrides);
    if !ok return result;

    deleted := child(*tree, "deleted");
    if deleted for *item: deleted.items {
        id, ok2 := Json.as_s64(item);
        if ok2 array_add(*result, id);
    }

    return result;
}

// Whether an item of a prefab tree is part of a nested prefab (it has its own `Prefab_Instance`).
is_nested_item :: (item: *Value) -> bool {
    return child(child(item, "components"), "Prefab_Instance") != null;
}

// The item of a prefab tree with source id `id`, or null.
find_item :: (tree: *Value, id: s64) -> *Value {
    list := child(tree, "entities");
    if !list return null;
    for *item: list.items if member_id(item) == id return item;
    return null;
}

// Whether a JSON array of strings has `name`.
contains_name :: (list: *Value, name: string) -> bool {
    if !list return false;

    for *item: list.items {
        text, ok := Json.as_string(item);
        if ok && text == name return true;
    }

    return false;
}
