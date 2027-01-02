// The entity-component store.
//
// Entities with the same set of components share an archetype: one table whose columns are packed
// arrays, one per component type, with one row per entity. Systems walk the tables a column at a
// time (`for view: query(world, .[Transform, Spin])`), so a hot loop reads contiguous memory and
// never follows a pointer per entity. An `Entity` is an index plus a generation; a stale handle
// (its entity despawned, the slot reused) is detected instead of reading someone else's data.
//
// Order is deterministic: archetypes keep the order they were created in and rows the order their
// entities arrived in (removal moves the last row into the hole), so the same commands always give
// the same iteration order. Networking and replays rely on that.

// A handle to an entity. `index` names a slot; `generation` must match the slot's for the handle to
// be alive. The zero value is "no entity".
//
// ```jai
// world: World;
// defer free(*world);
// e := spawn(*world);
// assert(alive(*world, e));
// despawn(*world, e);
// assert(!alive(*world, e));
// ```
Entity :: struct {
    index: u32;
    generation: u32;
}

// No entity.
NO_ENTITY :: Entity.{};

operator == :: (a: Entity, b: Entity) -> bool {
    return a.index == b.index && a.generation == b.generation;
}

// Whether the handle names an entity at all (it may still be stale; see `alive`).
is_valid :: inline (e: Entity) -> bool {
    return e.generation != 0;
}

// The most component types one program may register.
MAX_COMPONENTS :: 128;

// Which component types an archetype holds, one bit per registered type.
Component_Mask :: struct {
    bits: [MAX_COMPONENTS / 64] u64;
}

operator == :: (a: Component_Mask, b: Component_Mask) -> bool {
    for a.bits if it != b.bits[it_index] return false;
    return true;
}

// Sets bit `id`.
set :: (mask: *Component_Mask, id: s32) {
    mask.bits[id / 64] |= (cast(u64) 1) << cast(u64) (id % 64);
}

// Clears bit `id`.
clear :: (mask: *Component_Mask, id: s32) {
    mask.bits[id / 64] &= ~((cast(u64) 1) << cast(u64) (id % 64));
}

// Whether bit `id` is set.
has :: (mask: Component_Mask, id: s32) -> bool {
    return (mask.bits[id / 64] & ((cast(u64) 1) << cast(u64) (id % 64))) != 0;
}

// Whether `mask` has every bit of `wanted`.
has_all :: (mask: Component_Mask, wanted: Component_Mask) -> bool {
    for wanted.bits if (mask.bits[it_index] & it) != it return false;
    return true;
}

// Whether `mask` shares any bit with `other`.
has_any :: (mask: Component_Mask, other: Component_Mask) -> bool {
    for other.bits if (mask.bits[it_index] & it) != 0 return true;
    return false;
}

// What the engine knows about a component type. Built from the type's reflection data the first
// time the type is used, and kept for the whole program.
Component_Info :: struct {
    id: s32;
    type: Type;
    info: *Type_Info_Struct;
    name: string;
    size: s64;
    alignment: s64;
    holds_arrays: bool; // it has `[..]` members, which the world owns (component_arrays.jai)
    flags: Component_Flags;
    owner: s32; // 0: the program itself; otherwise the hot-reload slot whose library declares it (hot.jai)
    retired: bool; // its library no longer declares it: it holds no data and keeps its id
}

// How the engine treats a component. Set from notes on the struct (`struct @Replicated { ... }`): `@Replicated`, `@Transient`
// (never saved with the scene), `@Hidden` (not shown in the editor's inspector).
//
// ```jai
// Health :: struct @Replicated {
//     hp: float = 100;
// }
// ```
Component_Flags :: enum_flags u8 {
    REPLICATED;
    TRANSIENT;
    HIDDEN;
    TAG; // no fields: membership is the data
}

// Every component type the program has used, in order of first use. Shared by every world, so a
// component has the same id everywhere (the network relies on that).
component_registry: [..] Component_Info;

// The registry entry for `T`, registering it on first use.
//
// ```jai
// Speed :: struct {
//     value: float;
// }
// info := component_info(Speed);
// assert(info.size == 4 && info.name == "Speed");
// ```
component_info :: ($T: Type) -> *Component_Info {
    return component_info_of(T);
}

// The registry entry for a type known only at run time.
component_info_of :: (type: Type) -> *Component_Info {
    if hot_link return library_component_info(type);

    for *component_registry if it.type == type return it;

    adopted := adopt_library_component(type);
    if adopted return adopted;

    assert(component_registry.count < MAX_COMPONENTS, "too many component types");

    entry := describe_component(type);
    entry.id = cast(s32) component_registry.count;

    reserve_component_registry();

    array_add(*component_registry, entry);

    return *component_registry[component_registry.count - 1];
}

// What the registry records about a struct type, with no id and no owner. Hot reload describes a library's new
// version of a component this way.
describe_component :: (type: Type) -> Component_Info {
    info := cast(*Type_Info) type;

    assert(info.type == .STRUCT, "components must be structs");

    struct_info := cast(*Type_Info_Struct) info;
    entry: Component_Info;
    entry.type = type;
    entry.info = struct_info;
    entry.name = struct_info.name;
    entry.size = info.runtime_size;
    entry.holds_arrays = holds_arrays(info);
    entry.alignment = max(struct_info.alignment, 1);

    if has_note(struct_info.notes, "Replicated") entry.flags |= .REPLICATED;
    if has_note(struct_info.notes, "Transient") entry.flags |= .TRANSIENT;
    if has_note(struct_info.notes, "Hidden") entry.flags |= .HIDDEN;

    if entry.size == 0 entry.flags |= .TAG;

    if !(entry.flags & .TRANSIENT) check_asset_members(struct_info);

    return entry;
}

// The id of component type `T` (registering it on first use).
component_id :: inline ($T: Type) -> s32 {
    return component_info_of(T).id;
}

// The registry entry with this name, or null. Used by scene loading and the editor. A component's
// old name (`COMPONENT_RENAMES`) finds it too, so files saved before a rename still load.
//
// ```jai
// Tagged :: struct {
//     value: int;
// }
// component_info(Tagged);
// assert(find_component("Tagged") != null);
// ```
find_component :: (name: string) -> *Component_Info {
    for *component_registry if it.name == name return it;

    for COMPONENT_RENAMES {
        if it.old == name return find_component(it.new);
    }

    return null;
}

// A component's old name and the name it has now. The new component keeps the old one's field names,
// so its values carry over.
Component_Rename :: struct {
    old: string;
    new: string;
}

// Components that were renamed: files that use the old name load as the new one.
COMPONENT_RENAMES :: Component_Rename.[
    .{ "Text_Label", "Text" },
];

// One packed array of a component, inside an archetype.
Column :: struct {
    component: s32;
    size: s64;
    data: *u8;
}

// A table of every entity that has exactly the archetype's components.
Archetype :: struct {
    id: s32;
    mask: Component_Mask;
    columns: [..] Column; // sorted by component id
    entities: [..] Entity; // row -> entity
    count: s64;
    capacity: s64;

    // Cached moves: adding or removing component `id` leads to this archetype (-1: unknown yet).
    add_edges: [MAX_COMPONENTS] s32;
    remove_edges: [MAX_COMPONENTS] s32;
}

// Where an entity's data lives.
Entity_Record :: struct {
    archetype: s32 = -1;
    row: s32;
    generation: u32;
}

// One structural change queued while systems iterate.
Command :: struct {
    kind: enum u8 {
        SPAWN;
        DESPAWN;
        ADD;
        REMOVE;
    };
    entity: Entity;
    component: s32;
    value_offset: s64; // into Commands.values
}

// A queue of changes applied at the next `flush`. Systems record here while they walk tables,
// because adding or removing a component moves an entity to another table.
//
// ```jai
// world: World;
// defer free(*world);
// e := spawn(*world);
// queue_despawn(*world, e);
// assert(alive(*world, e));
// flush(*world);
// assert(!alive(*world, e));
// ```
Commands :: struct {
    list: [..] Command;
    values: [..] u8;
}

// Counters for the work the store does, for tests and the profiler.
World_Stats :: struct {
    spawned: s64;
    despawned: s64;
    moves: s64; // entities moved between archetypes
    column_growths: s64; // heap allocations made by tables
    rows_visited: s64; // rows handed to systems through queries
}

// Every entity and its components.
World :: struct {
    records: [..] Entity_Record;
    free_slots: [..] u32;
    archetypes: [..] *Archetype;
    commands: Commands;
    stats: World_Stats;
    alive_count: s64;
    tick: u64;
    allocator: Allocator;
}

// Creates an entity with no components.
spawn :: (world: *World) -> Entity {
    init_if_needed(world);

    index: u32;

    if world.free_slots.count {
        index = pop(*world.free_slots);
    } else {
        index = cast(u32) world.records.count;
        array_add(*world.records, .{ generation = 0 });
    }

    record := *world.records[index];
    record.generation += 1;
    if record.generation == 0 record.generation = 1;

    e := Entity.{ index, record.generation };

    place(world, e, 0);
    world.alive_count += 1;
    world.stats.spawned += 1;

    return e;
}

// Makes the next spawns return `handles`, the first one first, so what was removed comes back under the handles that
// components, the history and the selection still hold. False, having changed nothing, when one of their slots has a
// living entity in it.
//
// ```jai
// world: World;
// defer free(*world);
// e := spawn(*world);
// despawn(*world, e);
// assert(claim_handles(*world, .[e]));
// assert(spawn(*world) == e);
// ```
claim_handles :: (world: *World, handles: [] Entity) -> bool {
    init_if_needed(world);

    top: u32 = 0;

    for handles {
        if it.index < cast(u32) world.records.count && world.records[it.index].archetype >= 0 return false;
        top = max(top, it.index + 1);
    }

    while world.records.count < top array_add(*world.records, .{});

    // The free slots again, the claimed ones last: the lowest of the others is handed out first.
    world.free_slots.count = 0;

    for 1..world.records.count {
        index := world.records.count - it;
        wanted := false;

        for handles if it.index == cast(u32) index {
            wanted = true;
            break;
        }

        if !wanted && world.records[index].archetype < 0 array_add(*world.free_slots, cast(u32) index);
    }

    // A slot's generation is one short of the handle's, which spawning adds.
    for 1..handles.count {
        handle := handles[handles.count - it];
        world.records[handle.index].generation = handle.generation - 1;
        array_add(*world.free_slots, handle.index);
    }

    return true;
}

// Creates an entity with these components set to these values.
//
// ```jai
// Pos :: struct {
//     x: float;
// }
// Vel :: struct {
//     x: float;
// }
// world: World;
// defer free(*world);
// e := spawn_with(*world, Pos.{ 1 }, Vel.{ 2 });
// assert(get(*world, e, Pos).x == 1);
// ```
spawn_with :: (world: *World, values: ..Any) -> Entity {
    e := spawn(world);
    for values add_any(world, e, it);
    return e;
}

// Removes an entity and all its components. A stale handle does nothing.
despawn :: (world: *World, e: Entity) {
    if !alive(world, e) return;

    index := e.index; // `e` may be the handle stored in the row that is about to be reused
    record := *world.records[index];

    archetype := world.archetypes[record.archetype];

    free_row_arrays(archetype, record.row);
    remove_row(world, archetype, record.row);
    record.archetype = -1;
    record.generation += 1;
    if record.generation == 0 record.generation = 1;

    array_add(*world.free_slots, index);
    world.alive_count -= 1;
    world.stats.despawned += 1;
}

// Whether the handle names a living entity.
alive :: (world: *World, e: Entity) -> bool {
    if e.generation == 0 || e.index >= cast(u32) world.records.count return false;
    record := world.records[e.index];
    return record.generation == e.generation && record.archetype >= 0;
}

// How many entities are alive.
entity_count :: (world: *World) -> s64 {
    return world.alive_count;
}

// Adds component `value` to the entity, or overwrites it if the entity has one.
//
// ```jai
// Score :: struct {
//     points: int;
// }
// world: World;
// defer free(*world);
// e := spawn(*world);
// add(*world, e, Score.{ 10 });
// add(*world, e, Score.{ 20 });
// assert(get(*world, e, Score).points == 20);
// ```
add :: (world: *World, e: Entity, value: $T) {
    info := component_info_of(T);
    add_raw(world, e, info.id, *value);
}

// `add` for a value whose type is known at run time (scene loading, the editor).
add_any :: (world: *World, e: Entity, value: Any) {
    info := component_info_of(cast(Type) value.type);
    add_raw(world, e, info.id, value.value_pointer);
}

// Adds a component given by id, copying `size` bytes from `source` (zero-filled if null).
add_raw :: (world: *World, e: Entity, id: s32, source: *void) {
    if !alive(world, e) return;

    auto_release_temp();

    // `e` is the caller's value, read in place, and `source` may point anywhere: moving the entity
    // rewrites table rows and replaces columns that grow, so both are copied first.
    entity := e;
    info := *component_registry[id];
    size := info.size;

    if source && size {
        copy := cast(*u8) talloc(size);

        memcpy(copy, source, size);
        if info.holds_arrays own_arrays(info.info, copy, world.allocator, keep_allocators = false);
        source = copy;
    }

    move_in_raw(world, entity, id, source);
}

// Removes component `T` from the entity, if it has it.
remove_component :: (world: *World, e: Entity, $T: Type) {
    remove_raw(world, e, component_id(T));
}

// `remove` by component id.
remove_raw :: (world: *World, e: Entity, id: s32) {
    if !alive(world, e) return;

    record := *world.records[e.index];
    from := world.archetypes[record.archetype];

    if !has(from.mask, id) return;

    if component_registry[id].holds_arrays free_arrays(component_registry[id].info, component_pointer(world, e, id));

    to := archetype_after_remove(world, from, id);

    move_entity(world, e, from, to);
}

// Whether the entity has component `T`.
has :: (world: *World, e: Entity, $T: Type) -> bool {
    if !alive(world, e) return false;
    return has(world.archetypes[world.records[e.index].archetype].mask, component_id(T));
}

// Whether the entity has the component with this id.
has_raw :: (world: *World, e: Entity, id: s32) -> bool {
    if !alive(world, e) return false;
    return has(world.archetypes[world.records[e.index].archetype].mask, id);
}

// A pointer to the entity's component `T`, or null if it has none or is dead. The pointer is valid
// until the entity changes archetype or its table grows.
get :: (world: *World, e: Entity, $T: Type) -> *T {
    return cast(*T) component_pointer(world, e, component_id(T));
}

// A reference to a component of another entity, for a script's parameter: the entity, typed by the
// component it must have. The inspector takes an entity dragged from the hierarchy onto the field
// only when that entity has a `T`, and scenes save it like an `Entity`.
//
// ```jai
// Follow :: struct @Script {
//     target: Component_Handle(Transform);
// }
// world: World;
// defer free(*world);
// e := spawn_with(*world, Transform.{});
// follow := Follow.{ target = .{ e } };
// assert(resolve(*world, follow.target) != null);
// despawn(*world, e);
// assert(resolve(*world, follow.target) == null);
// ```
Component_Handle :: struct($T: Type) {
    entity: Entity;
}

// The component a reference names, or null when the entity is gone or has no such component.
resolve :: (world: *World, ref: Component_Handle($T)) -> *T {
    return get(world, ref.entity, T);
}

// A pointer to a component by id, or null.
component_pointer :: (world: *World, e: Entity, id: s32) -> *u8 {
    if !alive(world, e) return null;

    record := world.records[e.index];
    archetype := world.archetypes[record.archetype];
    column := find_column(archetype, id);

    if !column return null;

    return column.data + column.size * record.row;
}

// Queues a spawn; returns the handle it will have. The entity exists right away (with no
// components), so further queued adds may name it.
queue_spawn :: (world: *World) -> Entity {
    return spawn(world);
}

// Queues a despawn for the next `flush`.
queue_despawn :: (world: *World, e: Entity) {
    array_add(*world.commands.list, .{ kind = .DESPAWN, entity = e });
}

// Queues adding (or overwriting) a component for the next `flush`.
queue_add :: (world: *World, e: Entity, value: $T) {
    init_if_needed(world);
    info := component_info_of(T);
    offset := world.commands.values.count;

    array_resize(*world.commands.values, offset + info.size, initialize = false);
    memcpy(world.commands.values.data + offset, *value, info.size);
    if info.holds_arrays own_arrays(info.info, world.commands.values.data + offset, world.allocator, keep_allocators = false);

    array_add(*world.commands.list, .{ kind = .ADD, entity = e, component = info.id, value_offset = offset });
}

// Queues removing a component for the next `flush`.
queue_remove :: (world: *World, e: Entity, $T: Type) {
    array_add(*world.commands.list, .{ kind = .REMOVE, entity = e, component = component_id(T) });
}

// Applies queued commands in the order they were queued.
flush :: (world: *World) {
    for world.commands.list {
        if it.kind == {
            case .DESPAWN; despawn(world, it.entity);
            case .ADD; move_in_raw(world, it.entity, it.component, world.commands.values.data + it.value_offset);
            case .REMOVE; remove_raw(world, it.entity, it.component);
            case .SPAWN;
        }
    }

    world.commands.list.count = 0;
    world.commands.values.count = 0;
}

// A set of archetypes to walk: every one holding all of `with` and none of `without`.
Query :: struct {
    world: *World;
    with: Component_Mask;
    without: Component_Mask;
}

// One archetype's rows, as a query hands them out. `column` turns it into typed slices.
View :: struct {
    world: *World;
    archetype: *Archetype;
    count: s64;
}

// The archetypes that have all of `with` and none of `without`. Iterate it with `for`, which gives
// one `View` per matching table with at least one row:
//
// ```jai
// Pos :: struct {
//     x: float;
// }
// Vel :: struct {
//     x: float;
// }
// world: World;
// defer free(*world);
// for 1..10 spawn_with(*world, Pos.{}, Vel.{ 1 });
// for view: query(*world, .[Pos, Vel]) {
//     pos := column(view, Pos);
//     vel := column(view, Vel);
//     for *pos it.x += vel[it_index].x;
// }
// total := 0.0;
// for view: query(*world, .[Pos]) for column(view, Pos) total += it.x;
// assert(total == 10);
// ```
query :: (world: *World, with: [] Type, without: [] Type = .[]) -> Query {
    init_if_needed(world);

    q: Query;
    q.world = world;
    for with set(*q.with, component_info_of(it).id);
    for without set(*q.without, component_info_of(it).id);

    return q;
}

// Walks a query's tables in creation order. `it` is a `View`; `it_index` counts matching tables.
for_expansion :: (q: Query, body: Code, flags: For_Flags) #expand {
    matched := -1;

    for archetype: q.world.archetypes {
        if !archetype.count continue;
        if !has_all(archetype.mask, q.with) continue;
        if has_any(archetype.mask, q.without) continue;

        matched += 1;
        q.world.stats.rows_visited += archetype.count;
        `it := View.{ q.world, archetype, archetype.count };
        `it_index := matched;

        #insert body;
    }
}

// How many entities a query matches.
count :: (q: Query) -> s64 {
    total := 0;
    for q total += it.count;
    return total;
}

// The rows of component `T` in this view, as a slice into the table. `T` must be in the query.
column :: (view: View, $T: Type) -> [] T {
    c := find_column(view.archetype, component_id(T));

    assert(c != null, "the view's archetype has no % column", T);

    result: [] T;
    result.data = cast(*T) c.data;
    result.count = view.count;

    return result;
}

// The rows of component `T`, or an empty slice when the view's table does not have it (for
// optional components).
column_or_empty :: (view: View, $T: Type) -> [] T {
    c := find_column(view.archetype, component_id(T));
    if !c return .[];

    result: [] T;
    result.data = cast(*T) c.data;
    result.count = view.count;

    return result;
}

// The entities of the view's rows, in row order.
entities :: (view: View) -> [] Entity {
    return array_view(view.archetype.entities, 0, view.count);
}

// The first entity a query matches, or NO_ENTITY.
first :: (q: Query) -> Entity {
    for q return it.archetype.entities[0];
    return NO_ENTITY;
}

// Releases every table and record.
free :: (world: *World) {
    free_all_arrays(world);

    for world.archetypes {
        for c: it.columns Basic.free(c.data,, world.allocator);
        array_free(it.columns);
        array_free(it.entities);
        Basic.free(it,, world.allocator);
    }

    array_free(world.archetypes);
    array_free(world.records);
    array_free(world.free_slots);
    array_free(world.commands.list);
    array_free(world.commands.values);
    world.* = .{};
}

// Removes every entity but keeps the tables, so a level can be reloaded without reallocating.
clear :: (world: *World) {
    free_all_arrays(world);

    for world.archetypes it.count = 0;

    for *world.records {
        if it.archetype >= 0 {
            it.generation += 1;
            if it.generation == 0 it.generation = 1;
            array_add(*world.free_slots, cast(u32) it_index);
        }

        it.archetype = -1;
    }

    world.alive_count = 0;
    world.commands.list.count = 0;
    world.commands.values.count = 0;
}

// Every component of the entity, as (info, pointer) pairs in id order. For the inspector and
// serialization.
components_of :: (world: *World, e: Entity) -> [..] Component_Ref {
    result: [..] Component_Ref;
    result.allocator = temp;
    if !alive(world, e) return result;

    record := world.records[e.index];
    archetype := world.archetypes[record.archetype];

    for c: archetype.columns {
        array_add(*result, .{ *component_registry[c.component], c.data + c.size * record.row });
    }

    return result;
}

// A component of a particular entity: its type and where its value is.
Component_Ref :: struct {
    info: *Component_Info;
    data: *u8;
}

#scope_module

// `add_raw` for a value whose arrays are handed to the world, which frees them if `e` is dead.
// `source` must not point into one of the world's tables.
move_in_raw :: (world: *World, e: Entity, id: s32, source: *void) {
    info := *component_registry[id];

    if !alive(world, e) {
        if source && info.holds_arrays free_arrays(info.info, source);
        return;
    }

    from := world.archetypes[world.records[e.index].archetype];

    if !has(from.mask, id) {
        to := archetype_after_add(world, from, id);

        move_entity(world, e, from, to);
    }

    destination := component_pointer(world, e, id);

    info = *component_registry[id];
    if info.holds_arrays free_arrays(info.info, destination);

    if source memcpy(destination, source, info.size);
    else default_component(id, destination);
}

init_if_needed :: (world: *World) {
    if world.archetypes.count return;

    if !world.allocator.proc world.allocator = context.allocator;

    world.records.allocator = world.allocator;
    world.free_slots.allocator = world.allocator;
    world.archetypes.allocator = world.allocator;
    world.commands.list.allocator = world.allocator;
    world.commands.values.allocator = world.allocator;

    // Archetype 0 is the empty one every entity starts in.
    create_archetype(world, .{});
}

create_archetype :: (world: *World, mask: Component_Mask) -> *Archetype {
    archetype := New(Archetype,, world.allocator);
    archetype.id = cast(s32) world.archetypes.count;
    archetype.mask = mask;
    archetype.columns.allocator = world.allocator;
    archetype.entities.allocator = world.allocator;

    for *archetype.add_edges it.* = -1;
    for *archetype.remove_edges it.* = -1;

    for component_registry {
        if !has(mask, cast(s32) it_index) continue;
        array_add(*archetype.columns, .{ component = cast(s32) it_index, size = it.size });
    }

    array_add(*world.archetypes, archetype);
    world.stats.column_growths += 1;

    return archetype;
}

find_archetype :: (world: *World, mask: Component_Mask) -> *Archetype {
    for world.archetypes if it.mask == mask return it;
    return create_archetype(world, mask);
}

archetype_after_add :: (world: *World, from: *Archetype, id: s32) -> *Archetype {
    if from.add_edges[id] >= 0 return world.archetypes[from.add_edges[id]];

    mask := from.mask;

    set(*mask, id);
    to := find_archetype(world, mask);

    from.add_edges[id] = to.id;
    to.remove_edges[id] = from.id;

    return to;
}

archetype_after_remove :: (world: *World, from: *Archetype, id: s32) -> *Archetype {
    if from.remove_edges[id] >= 0 return world.archetypes[from.remove_edges[id]];

    mask := from.mask;

    clear(*mask, id);
    to := find_archetype(world, mask);

    from.remove_edges[id] = to.id;
    to.add_edges[id] = from.id;

    return to;
}

find_column :: (archetype: *Archetype, id: s32) -> *Column {
    // Columns are few and sorted; a linear scan beats a search here.
    for *archetype.columns {
        if it.component == id return it;
        if it.component > id break;
    }

    return null;
}

reserve_row :: (world: *World, archetype: *Archetype) -> s64 {
    if archetype.count == archetype.capacity {
        capacity := max(archetype.capacity * 2, 16);

        for *archetype.columns {
            if it.size == 0 continue;

            data := cast(*u8) alloc(capacity * it.size,, world.allocator);

            if it.data {
                memcpy(data, it.data, archetype.count * it.size);
                Basic.free(it.data,, world.allocator);
            }

            it.data = data;
        }

        archetype.capacity = capacity;
        world.stats.column_growths += 1;
    }

    row := archetype.count;

    archetype.count += 1;

    if archetype.entities.count < archetype.count array_resize(*archetype.entities, archetype.count, initialize = false);

    return row;
}

place :: (world: *World, e: Entity, archetype_id: s32) {
    archetype := world.archetypes[archetype_id];
    row := reserve_row(world, archetype);
    archetype.entities[row] = e;

    record := *world.records[e.index];
    record.archetype = archetype_id;
    record.row = cast(s32) row;
}

// Frees the arrays that the components in one row own.
free_row_arrays :: (archetype: *Archetype, row: s64) {
    for archetype.columns {
        info := *component_registry[it.component];
        if info.holds_arrays free_arrays(info.info, it.data + row * it.size);
    }
}

// Frees the arrays of every component, stored and queued.
free_all_arrays :: (world: *World) {
    for archetype: world.archetypes {
        for 0..archetype.count - 1 free_row_arrays(archetype, it);
    }

    for world.commands.list {
        if it.kind != .ADD continue;

        info := *component_registry[it.component];
        if info.holds_arrays free_arrays(info.info, world.commands.values.data + it.value_offset);
    }
}

// Removes a row by moving the last row into it.
remove_row :: (world: *World, archetype: *Archetype, row: s64) {
    last := archetype.count - 1;

    if row != last {
        for archetype.columns {
            if it.size == 0 continue;
            memcpy(it.data + row * it.size, it.data + last * it.size, it.size);
        }

        moved := archetype.entities[last];

        archetype.entities[row] = moved;
        world.records[moved.index].row = cast(s32) row;
    }

    archetype.count -= 1;
}

move_entity :: (world: *World, e: Entity, from: *Archetype, to: *Archetype) {
    record := *world.records[e.index];
    old_row := record.row;
    new_row := reserve_row(world, to);
    to.entities[new_row] = e;

    // Copy the columns the two tables share; both lists are sorted by id.
    j := 0;

    for *destination: to.columns {
        while j < from.columns.count && from.columns[j].component < destination.component j += 1;

        if j < from.columns.count && from.columns[j].component == destination.component {
            source := from.columns[j];
            if destination.size memcpy(destination.data + new_row * destination.size, source.data + old_row * source.size, destination.size);
        } else if destination.size {
            default_component(destination.component, destination.data + new_row * destination.size);
        }
    }

    remove_row(world, from, old_row);

    record.archetype = to.id;
    record.row = cast(s32) new_row;
    world.stats.moves += 1;
}

// Writes the type's default value (its initializer, or zeros).
default_component :: (id: s32, destination: *u8) {
    info := component_registry[id];
    if !info.size return;

    if info.info.initializer info.info.initializer(destination);
    else memset(destination, 0, info.size);
}

#scope_file

Basic :: #import "Basic";
