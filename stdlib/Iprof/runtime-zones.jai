// The deepest nesting of zones that is tracked.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:19:35]
MAX_DEPTH :: 100;
#scope_module
// The most entries the zone hash table grows to.
MAX_HASH_SIZE :: 65536;
#scope_export
#scope_module
// How many entries the zone hash table starts with.
INIT_HASH_SIZE :: 256;
#scope_export
#scope_module
// How many zones manual mode can profile.
MAX_PROFILING_ZONES_FOR_MANUAL_MODE :: 2048;
#scope_export

// The zones of the program in manual mode, where there is a fixed number of them.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:57:49], [@jblow-stream-2021-11-21-changing-laws-universe, 1:01:57], [@jblow-stream-cutting-down-trees, 0:27:38]
#if MANUAL_MODE zones: [MAX_PROFILING_ZONES_FOR_MANUAL_MODE] Zone;
// The zones of the program when they are instrumented by the plugin.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:57:49], [@jblow-stream-2021-11-21-changing-laws-universe, 1:01:57], [@jblow-stream-cutting-down-trees, 0:27:38]
else zones: [] Zone;
#scope_module
// The profiling data of each zone, by zone index.
caches: [] *Zone_Profiling_Data;
#scope_export
#scope_module
// Scratch profiling data that is cleared and reused.
dummy: Zone_Profiling_Data;
#scope_export
#scope_module
// A second scratch profiling data that is cleared and reused.
dummy2: Zone_Profiling_Data;
#scope_export
#scope_module
// The profiling data of the zone that is running now.
stack: *Zone_Profiling_Data;
#scope_export
// A hash table from a zone to its profiling data.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:19:35]
zone_hash: [..] *Zone_Profiling_Data;
#scope_module
// How many entries `zone_hash` holds.
zone_hash_count: s64 = 0;
#scope_export
#scope_module
// The mask that turns a zone's hash into a slot of `zone_hash`.
zone_hash_mask: u64 = 0;
#scope_export
#scope_module
// The seconds one clock tick takes.
timestamps_to_seconds: float64;
#scope_export
#scope_module
// The smoothed clock rate, in ticks per second.
integer_timestamps_per_second: History_Scalar;
#scope_export

// Starts the clock and the zone tables. Everything that needs them calls it first, so calling it yourself is optional.
// Sources: [@c4llv07e/jai_projects, graph.jai:275]
init_runtime :: () {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if profile_ready return;

    profile_owner = context.default_allocator;
    Profile_Pool.set_allocators(*profile_pool, profile_owner);
    frequency, frequency_ok := profile_clock_frequency();

    assert(frequency_ok && frequency > 0, "Iprof: profiling clock initialization failed");
    initial, initial_ok := profile_clock_ticks();

    assert(initial_ok, "Iprof: profiling clock initialization failed");
    profile_last_tick = initial;
    last_integer_timestamp = initial;
    profile_nominal_seconds = 1.0 / cast(float64) frequency;
    last_update_time = cast(float64) initial * profile_nominal_seconds;
    timestamps_to_seconds = 1.0 / cast(float64) frequency;
    value := cast(float64) frequency;

    integer_timestamps_per_second.values = .[value, value, value];
    dummy = .{};
    dummy.t_self_start = initial;
    stack = *dummy;
    assert(zones.count >= 0);
    push_allocator(profile_owner);
    array_resize(*caches, zones.count);
    profile_resize_hash(INIT_HASH_SIZE);
    profile_ready = true;
}

// Opens a zone and returns its node in the call tree.
Stack_Push :: (zone: *Zone) -> *Zone_Profiling_Data {
    return profile_push(zone, null);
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

// The hash-table key of a zone under a given parent.
hash :: (z: *Zone, s: *Zone_Profiling_Data) -> u64 #no_aoc {
    assert(z != null);
    return z.hash + cast(u64) s;
}

// Makes a call tree node for `zone` under `parent`.
createStackNode :: (zone: *Zone, parent: *Zone_Profiling_Data) -> *Zone_Profiling_Data {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if !profile_ready init_runtime();

    assert(zone != null);
    depth := count_recursion_depth(parent, zone);

    assert(depth >= 0, "Iprof: invalid profiling parent chain");
    push_allocator(profile_owner);
    node := cast(*Zone_Profiling_Data) Profile_Pool.get(*profile_pool, size_of(Zone_Profiling_Data));

    assert(node != null, "Iprof: profiling pool allocation failed");
    node.* = .{};
    node.zone = zone;
    node.parent = parent;
    node.recursion_depth = depth;

    return node;
}

// Adds a node to the zone hash table, growing the table when it is half full.
insert_node :: (q: *Zone_Profiling_Data) #no_aoc {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    assert(q != null && q.zone != null && zone_hash.count > 0);
    if zone_hash_count >= zone_hash.count / 2 && zone_hash.count < MAX_HASH_SIZE profile_resize_hash(zone_hash.count * 2);

    assert(zone_hash_count < zone_hash.count, "Iprof: profiling node limit reached");
    profile_insert_slot(q);
}

// Resets the zone hash table to `size` slots, which must be a power of two. It fails while a zone is open.
init_zone_hash :: (size: s64) {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if !profile_ready init_runtime();

    assert(size > 0 && size <= MAX_HASH_SIZE && (size & (size - 1)) == 0);
    assert(profile_activation_count == 0, "Iprof: cannot reset a live profiling stack");
    push_allocator(profile_owner);
    array_free(zone_hash);
    zone_hash = type_of(zone_hash).{};
    zone_hash_count = 0;
    profile_resize_hash(size);
    for *cache: caches cache.* = null;
}

#scope_module
#import "Basic";

Profile_Activation :: struct {
    node: *Zone_Profiling_Data;
    hierarchical_start: s64;
}

Profile_Pool :: #import "Pool";
Profile_Trace :: #import "Extensions/Iprof_Trace/observer";

profile_pool: Profile_Pool.Pool;
profile_ready: bool;
profile_owner: Allocator;
profile_last_tick: s64;
profile_activation_count: s64;
profile_activations: [MAX_DEPTH] Profile_Activation;

profile_now :: () -> s64 {
    ticks, ok := profile_clock_ticks();
    assert(ok && ticks >= profile_last_tick, "Iprof: profiling clock failed or moved backward");
    profile_last_tick = ticks;
    return ticks;
}

profile_key_hash :: (zone: *Zone, parent: *Zone_Profiling_Data) -> u64 #no_aoc {
    return hash(zone, parent);
}

profile_find_node :: (zone: *Zone, parent: *Zone_Profiling_Data) -> *Zone_Profiling_Data {
    index := profile_key_hash(zone, parent) & zone_hash_mask;

    for 0..zone_hash.count - 1 {
        node := zone_hash[index];
        if !node return null;
        if node.zone == zone && node.parent == parent return node;
        index = (index + 1) & zone_hash_mask;
    }

    return null;
}

profile_insert_slot :: (node: *Zone_Profiling_Data) {
    index := profile_key_hash(node.zone, node.parent) & zone_hash_mask;

    for 0..zone_hash.count - 1 {
        if !zone_hash[index] {
            zone_hash[index] = node;
            zone_hash_count += 1;
            return;
        }

        index = (index + 1) & zone_hash_mask;
    }

    assert(false, "Iprof: profiling hash table is full");
}

profile_resize_hash :: (size: s64) {
    assert(size > 0 && size <= MAX_HASH_SIZE && (size & (size - 1)) == 0);
    push_allocator(profile_owner);
    replacement: [..] *Zone_Profiling_Data;

    array_resize(*replacement, size);
    old := zone_hash;

    zone_hash = replacement;
    zone_hash_mask = cast(u64) (size - 1);
    zone_hash_count = 0;
    for node: old if node profile_insert_slot(node);

    array_free(old);
}

profile_allocate_node :: (zone: *Zone, parent: *Zone_Profiling_Data) -> *Zone_Profiling_Data {
    node := createStackNode(zone, parent);
    insert_node(node);
    return node;
}

profile_push :: (zone: *Zone, cached: *Zone_Profiling_Data) -> *Zone_Profiling_Data {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if !profile_ready init_runtime();

    assert(zone != null && zone.initted, "Iprof: profiling zone is not initialized");
    assert(profile_activation_count < MAX_DEPTH, "Iprof: maximum profiling depth exceeded");
    parent := stack;

    assert(parent != null, "Iprof: profiling stack was modified");
    if profile_activation_count == 0 assert(parent == *dummy, "Iprof: profiling stack was modified");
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
    stack = node;
    Profile_Trace.emit(0, zone.name, now, profile_nominal_seconds);

    return node;
}

profile_zone_begin :: (zone_index: s64) {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if !profile_ready init_runtime();

    assert(zone_index >= 0 && zone_index < zones.count && caches.count == zones.count, "Iprof: invalid or resized profiling zone array (index %, zones %, caches %)", zone_index, zones.count, caches.count);
    node := profile_push(*zones[zone_index], caches[zone_index]);

    caches[zone_index] = node;
}

profile_zone_end :: () {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    assert(profile_ready && profile_activation_count > 0, "Iprof: zone_end without an active zone");
    activation := profile_activations[profile_activation_count - 1];

    assert(stack == activation.node && stack.parent != null, "Iprof: profiling stack was modified");
    now := profile_now();

    assert(now >= stack.t_self_start && now >= activation.hierarchical_start);
    Profile_Trace.emit(1, "", now, profile_nominal_seconds);
    stack.total_self_ticks += now - stack.t_self_start;
    stack.total_hier_ticks += now - activation.hierarchical_start;
    stack = stack.parent;
    stack.t_self_start = now;
    profile_activation_count -= 1;
}
