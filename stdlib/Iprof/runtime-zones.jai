// The deepest nesting of zones that is tracked. Zones opened below it are ignored, and their time counts
// toward the deepest tracked zone.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:19:35]
MAX_DEPTH :: 100;
// The zones of the program in manual mode, where there is a fixed number of them.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:57:49], [@jblow-stream-2021-11-21-changing-laws-universe, 1:01:57], [@jblow-stream-cutting-down-trees, 0:27:38]
#if MANUAL_MODE zones: [MANUAL_ZONE_LIMIT] Zone;
// The zones of the program when they are instrumented by the plugin.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:57:49], [@jblow-stream-2021-11-21-changing-laws-universe, 1:01:57], [@jblow-stream-cutting-down-trees, 0:27:38]
else zones: [] Zone;
// A hash table from a zone to its profiling data.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:19:35]
zone_hash: [..] *Call_Node;

// Starts the clock and the zone tables. Everything that needs them calls it first, so calling it yourself is optional.
// Sources: [@c4llv07e/jai_projects, graph.jai:275]
init_runtime :: () {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if profile_ready return;

    profile_thread = context.thread_index;
    profile_owner = context.default_allocator;
    Profile_Pool.set_allocators(*profile_pool, profile_owner);
    frequency, frequency_ok := profile_clock_frequency();

    assert(frequency_ok && frequency > 0, "Iprof: profiling clock initialization failed");
    initial, initial_ok := profile_clock_ticks();

    assert(initial_ok, "Iprof: profiling clock initialization failed");
    profile_last_tick = initial;
    last_update_tick = initial;
    profile_nominal_seconds = 1.0 / cast(float64) frequency;
    last_update_time = cast(float64) initial * profile_nominal_seconds;
    seconds_per_tick = 1.0 / cast(float64) frequency;
    value := cast(float64) frequency;

    ticks_per_second.values = .[value, value, value];
    root_node = .{};
    root_node.t_self_start = initial;
    open_node = *root_node;
    assert(zones.count >= 0);
    push_allocator(profile_owner);
    array_resize(*node_by_zone_slot, zones.count);
    profile_resize_hash(ZONE_TABLE_START_SIZE);
    profile_ready = true;
}

// Opens the zone in slot `zone_index` of `zones` (manual mode). Close it with `zone_end()`. The
// slot needs a `name` and `initted = true` first. Time until the matching `zone_end` counts
// toward the zone, and toward its parent for the hierarchical time.
//
// ```jai,skip_on(wasm)
// #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);
//
// main :: () {
//     zones[0].name = "work";
//     zones[0].initted = true;
//     zone_begin(0);
//     // ... the code to time ...
//     zone_end();
// }
// ```
// Sources: [@c4llv07e/jai_projects, graph.jai:58]
zone_begin :: inline (zone_index: s64) #expand {
    profile_zone_begin(zone_index);
}

// Closes the zone most recently opened with `zone_begin`. Calling it with no zone open fails an
// assert.
//
// ```jai,skip_on(wasm)
// #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false, DO_HISTORY = false);
//
// main :: () {
//     zones[0].name = "outer";
//     zones[0].initted = true;
//     zones[1].name = "inner";
//     zones[1].initted = true;
//
//     zone_begin(0);
//     zone_begin(1);
//     zone_end(); // closes "inner"
//     zone_end(); // closes "outer"
// }
// ```
// Sources: [@c4llv07e/jai_projects, graph.jai:59]
zone_end :: inline () {
    profile_zone_end();
}

#scope_module
#import "Basic";

Profile_Activation :: struct {
    node: *Call_Node;
    hierarchical_start: s64;
}

Profile_Pool :: #import "Pool";
Profile_Trace :: #import "Extensions/Iprof_Trace/observer";

profile_pool: Profile_Pool.Pool;
profile_ready: bool;
// The thread that started the runtime. The zone stack is a process global, so only this one is profiled
// automatically.
profile_thread: u32;
profile_owner: Allocator;
profile_last_tick: s64;
profile_activation_count: s64;
// How many ignored zones are open below `MAX_DEPTH`.
profile_untracked_count: s64;
profile_activations: [MAX_DEPTH] Profile_Activation;

profile_now :: () -> s64 {
    ticks, ok := profile_clock_ticks();
    assert(ok && ticks >= profile_last_tick, "Iprof: profiling clock failed or moved backward");
    profile_last_tick = ticks;
    return ticks;
}

profile_key_hash :: (zone: *Zone, parent: *Call_Node) -> u64 #no_aoc {
    return node_key(zone, parent);
}

profile_find_node :: (zone: *Zone, parent: *Call_Node) -> *Call_Node {
    index := profile_key_hash(zone, parent) & table_mask;

    for 0..zone_hash.count - 1 {
        node := zone_hash[index];
        if !node return null;
        if node.zone == zone && node.parent == parent return node;
        index = (index + 1) & table_mask;
    }

    return null;
}

profile_insert_slot :: (node: *Call_Node) {
    index := profile_key_hash(node.zone, node.parent) & table_mask;

    for 0..zone_hash.count - 1 {
        if !zone_hash[index] {
            zone_hash[index] = node;
            table_used += 1;
            return;
        }

        index = (index + 1) & table_mask;
    }

    assert(false, "Iprof: profiling hash table is full");
}

profile_resize_hash :: (size: s64) {
    assert(size > 0 && size <= ZONE_TABLE_MAX_SIZE && (size & (size - 1)) == 0);
    push_allocator(profile_owner);
    replacement: [..] *Call_Node;

    array_resize(*replacement, size);
    old := zone_hash;

    zone_hash = replacement;
    table_mask = cast(u64) (size - 1);
    table_used = 0;
    for node: old if node profile_insert_slot(node);

    array_free(old);
}

profile_allocate_node :: (zone: *Zone, parent: *Call_Node) -> *Call_Node {
    node := make_call_node(zone, parent);
    add_node_to_table(node);
    return node;
}

profile_push :: (zone: *Zone, cached: *Call_Node) -> *Call_Node {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if !profile_ready init_runtime();

    assert(zone != null && zone.initted, "Iprof: profiling zone is not initialized");
    parent := open_node;

    assert(parent != null, "Iprof: profiling stack was modified");
    if profile_activation_count == 0 assert(parent == *root_node, "Iprof: profiling stack was modified");
    else assert(parent == profile_activations[profile_activation_count - 1].node, "Iprof: profiling stack was modified");

    now := profile_now();

    assert(parent.t_self_start <= now);
    parent.total_self_ticks += now - parent.t_self_start;
    node := cached;
    if !node || node.zone != zone || node.parent != parent node = profile_find_node(zone, parent);
    if !node node = profile_allocate_node(zone, parent);

    assert(node.total_entry_count < 0xffffffff, "Iprof: profiling call count overflow");
    node.total_entry_count += 1;
    node.t_self_start = now;
    profile_activations[profile_activation_count] = .{ node, now };
    profile_activation_count += 1;
    open_node = node;
    Profile_Trace.emit(0, zone.name, now, profile_nominal_seconds);

    return node;
}

profile_zone_begin :: (zone_index: s64) {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if !profile_ready init_runtime();

    assert(zone_index >= 0 && zone_index < zones.count && node_by_zone_slot.count == zones.count, "Iprof: invalid or resized profiling zone array (index %, zones %, caches %)", zone_index, zones.count, node_by_zone_slot.count);

    if profile_activation_count == MAX_DEPTH {
        profile_untracked_count += 1;
        return;
    }

    node := profile_push(*zones[zone_index], node_by_zone_slot[zone_index]);

    node_by_zone_slot[zone_index] = node;
}

profile_zone_end :: () {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    assert(profile_ready && profile_activation_count > 0, "Iprof: zone_end without an active zone");

    if profile_untracked_count > 0 {
        profile_untracked_count -= 1;
        return;
    }

    activation := profile_activations[profile_activation_count - 1];

    assert(open_node == activation.node && open_node.parent != null, "Iprof: profiling stack was modified");
    now := profile_now();

    assert(now >= open_node.t_self_start && now >= activation.hierarchical_start);
    Profile_Trace.emit(1, "", now, profile_nominal_seconds);
    open_node.total_self_ticks += now - open_node.t_self_start;
    open_node.total_hier_ticks += now - activation.hierarchical_start;
    open_node = open_node.parent;
    open_node.t_self_start = now;
    profile_activation_count -= 1;
}
