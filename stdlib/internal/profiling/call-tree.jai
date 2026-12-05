#scope_module

// The call tree of timed zones and the table that finds a zone's node in it.

// The running totals of one zone in one place of the call tree (the same zone under another parent is a separate node).
Call_Node :: struct {
    t_self_start: s64;
    total_self_ticks: s64;
    total_hier_ticks: s64;
    total_entry_count: u32;
    parent: *Call_Node;
    zone: *Zone;
    recursion_depth: s32;
    profile_tracker_data_record: *Zone_Timing_Record;
}

// The smoothed self time, hierarchical time and call count of one zone in the call tree.
Zone_Timing_Record :: struct {
    self_time: Smoothed_Value;
    hierarchical_time: Smoothed_Value;
    entry_count: Smoothed_Value;
    max_recursion: s64;
}

// How many times `zone` already appears on the open-zone stack above `top`.
open_copies_of :: (top: *Call_Node, zone: *Zone) -> s32 {
    if !zone return 0;

    slow := top;
    fast := top;

    while fast && fast.parent {
        slow = slow.parent;
        fast = fast.parent.parent;
        if slow == fast {
            log_error("Iprof: cyclic profiling parent chain\n");
            return -1;
        }
    }

    result: s32;
    node := top;

    while node {
        if node.zone == zone {
            if result == 0x7fffffff {
                log_error("Iprof: recursion depth is not representable\n");
                return -1;
            }

            result += 1;
        }

        node = node.parent;
    }

    return result;
}

// The most entries the zone hash table grows to.
ZONE_TABLE_MAX_SIZE :: 65536;

// How many entries the zone hash table starts with.
ZONE_TABLE_START_SIZE :: 256;

// How many zones manual mode can profile.
MANUAL_ZONE_LIMIT :: 2048;

// The profiling data of each zone, by zone index.
node_by_zone_slot: [] *Call_Node;

// Scratch profiling data that is cleared and reused.
root_node: Call_Node;

// The profiling data of the zone that is running now.
open_node: *Call_Node;

// How many entries `zone_hash` holds.
table_used: s64 = 0;

// The mask that turns a zone's hash into a slot of `zone_hash`.
table_mask: u64 = 0;

// The seconds one clock tick takes.
seconds_per_tick: float64;

// The smoothed clock rate, in ticks per second.
ticks_per_second: Smoothed_Value;

// The hash-table key of a zone under a given parent.
node_key :: (z: *Zone, s: *Call_Node) -> u64 #no_aoc {
    assert(z != null);
    return z.hash + cast(u64) s;
}

// Makes a call tree node for `zone` under `parent`.
make_call_node :: (zone: *Zone, parent: *Call_Node) -> *Call_Node {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    if !profile_ready init_runtime();

    assert(zone != null);
    depth := open_copies_of(parent, zone);

    assert(depth >= 0, "Iprof: invalid profiling parent chain");
    push_allocator(profile_owner);
    node := cast(*Call_Node) Profile_Pool.get(*profile_pool, size_of(Call_Node));

    assert(node != null, "Iprof: profiling pool allocation failed");
    node.* = .{};
    node.zone = zone;
    node.parent = parent;
    node.recursion_depth = depth;

    return node;
}

// Adds a node to the zone hash table, growing the table when it is half full.
add_node_to_table :: (q: *Call_Node) #no_aoc {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    assert(q != null && q.zone != null && zone_hash.count > 0);
    if table_used >= zone_hash.count / 2 && zone_hash.count < ZONE_TABLE_MAX_SIZE profile_resize_hash(zone_hash.count * 2);

    assert(table_used < zone_hash.count, "Iprof: profiling node limit reached");
    profile_insert_slot(q);
}

// Calls `func` on every node of the call tree.
each_node :: (func: (z: *Call_Node)) {
    prior_runtime_guard := Iprof_Context.set_active(true);

    defer Iprof_Context.set_active(prior_runtime_guard);

    assert(func != null, "Iprof: traversal requires a callback");
    if !profile_ready return;

    // Nodes are persistent; table storage may be replaced during callbacks.
    push_allocator(profile_owner);
    snapshot: [..] *Call_Node;

    defer array_free(snapshot);
    for node: zone_hash if node array_add(*snapshot, node);
    for node: snapshot func(node);
}

#scope_file
#import "Basic";
