// The set of replicated components and the packed per-entity state built from it.

// Collects every component type marked `@Replicated` (and, if configured, `Transform`) into the
// schema, sorted by name so both ends number them the same way. Components must be known to the
// registry by now: use them once (`component_info(T)`) or call `net_replicate` before hosting.
build_schema :: (schema: *Net_Schema, config: *Net_Config) {
    if config.replicate_transform component_info(Transform).flags |= .REPLICATED;

    schema.components.count = 0;
    offset: s64;

    for *component_registry {
        if !(it.flags & .REPLICATED) continue;

        assert(schema.components.count < 64, "at most 64 replicated component types");

        entry: Schema_Component;
        entry.id = it.id;
        entry.name = it.name;
        entry.initializer = it.info.initializer;
        entry.codec = codec_for(it.type);
        entry.size = it.size;

        text := component_schema_text(it.type);

        entry.hash = fnv_hash(text);
        free(text);

        array_add(*schema.components, entry);
    }

    // Sort by name (insertion sort: a handful of entries).
    for i: 1..schema.components.count - 1 {
        j := i;

        while j > 0 && name_before(schema.components[j].name, schema.components[j - 1].name) {
            swap := schema.components[j - 1];
            schema.components[j - 1] = schema.components[j];
            schema.components[j] = swap;
            j -= 1;
        }
    }

    hash := fnv_hash("jacket-net");

    for *schema.components {
        offset = (offset + 15) & ~15;
        it.offset = offset;
        offset += it.size;

        hash = fnv_hash(it.name, hash);
        hash = fnv_hash(cast([] u8) bytes_of(it.hash), hash);
    }

    schema.state_size = (offset + 15) & ~15;
    schema.hash = hash;
}

// Marks component types as replicated even if their struct has no `@Replicated` note, and makes
// sure they are registered. Call it before `net_host` or `net_join`.
//
// ```jai,no_run
// net_replicate(Health, Score);
// ```
net_replicate :: (types: ..Type) {
    for types component_info_of(it).flags |= .REPLICATED;
}

// The index of a component type in the schema, or -1.
schema_index :: (schema: *Net_Schema, id: s32) -> s32 {
    for schema.components if it.id == id return cast(s32) it_index;
    return -1;
}

// The `Component_Desc` list of the schema, for the handshake.
describe_schema :: (schema: *Net_Schema) -> [..] Env.Component_Desc {
    list: [..] Env.Component_Desc;
    list.allocator = temp;

    for schema.components {
        array_add(*list, .{ name = it.name, hash = it.hash });
    }

    return list;
}

// Why a peer's component list differs from ours, or an empty string if they match.
compare_schema :: (schema: *Net_Schema, theirs: [] Env.Component_Desc) -> string {
    for schema.components {
        found := false;

        for t: theirs {
            if t.name == it.name {
                found = true;
                if t.hash != it.hash return tprint("component % has a different layout", it.name);
            }
        }

        if !found return tprint("the other side does not replicate %", it.name);
    }

    for t: theirs {
        found := false;
        for schema.components if it.name == t.name found = true;
        if !found return tprint("this side does not replicate %", t.name);
    }

    return "";
}

// Writes a component's default value into `destination` (its initializer, or zeros).
init_default :: (component: *Schema_Component, destination: *u8) {
    if !component.size return;

    if component.initializer component.initializer(destination);
    else memset(destination, 0, component.size);
}

// Sizes an entity state for the schema and clears it.
state_reset :: (schema: *Net_Schema, state: *Entity_State) {
    state.tick = 0;
    state.mask = 0;
    if state.data.count != schema.state_size array_resize(*state.data, schema.state_size, initialize = false);
}

// A pointer to component `index` inside a state's data.
state_component :: inline (schema: *Net_Schema, state: *Entity_State, index: s64) -> *u8 {
    return state.data.data + schema.components[index].offset;
}

// Whether the state holds component `index`.
state_has :: inline (state: *Entity_State, index: s64) -> bool {
    return (state.mask & (cast(u64) 1 << cast(u64) index)) != 0;
}

// Marks component `index` present or absent.
state_set :: inline (state: *Entity_State, index: s64, present: bool) {
    bit := cast(u64) 1 << cast(u64) index;
    if present state.mask |= bit;
    else state.mask &= ~bit;
}

// Reads the entity's replicated components from the world into `state`.
capture_state :: (world: *World, schema: *Net_Schema, e: Entity, state: *Entity_State) {
    state_reset(schema, state);

    for schema.components {
        if !has_raw(world, e, it.id) continue;

        state_set(state, it_index, true);
        source := component_pointer(world, e, it.id);
        if it.size memcpy(state.data.data + it.offset, source, it.size);
    }
}

// Copies one state into another.
state_copy :: (to: *Entity_State, from: *Entity_State) {
    to.tick = from.tick;
    to.mask = from.mask;
    array_resize(*to.data, from.data.count, initialize = false);
    if from.data.count memcpy(to.data.data, from.data.data, from.data.count);
}

// The bytes of a u64 (for hashing).
bytes_of :: (value: u64) -> [] u8 {
    result: [] u8;
    result.data = alloc(8,, temp);
    memcpy(result.data, *value, 8);
    result.count = 8;

    return result;
}

// Whether `a` sorts before `b` (bytewise).
name_before :: (a: string, b: string) -> bool {
    n := min(a.count, b.count);

    for 0..n - 1 {
        if a[it] != b[it] return a[it] < b[it];
    }

    return a.count < b.count;
}
