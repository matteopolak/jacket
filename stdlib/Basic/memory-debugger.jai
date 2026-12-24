#if REPLACEMENT_INTERFACE == Own_Debugger_Interface {
    // The hooks the allocation calls go through when Basic's `MEMORY_DEBUGGER` parameter is on: Basic's
    // own, or the `REPLACEMENT_INTERFACE` passed to Basic.
    // Sources: [@jblow-stream-2022-01-01-making-value-people, 2:12:38], [@jblow-stream-value, 1:04:42], [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:31:00]
    Memory_Debugger :: struct {
        check_alloc :: _check_alloc;
        check_free :: _check_free;
        check_realloc :: _check_realloc;
        check_create_heap :: _check_create_heap;
        check_destroy_heap :: _check_destroy_heap;
    }
} else {
    // The hooks of the `REPLACEMENT_INTERFACE` that was passed to Basic.
    // Sources: [@jblow-stream-2022-01-01-making-value-people, 2:12:38], [@jblow-stream-value, 1:04:42], [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:31:00]
    Memory_Debugger :: REPLACEMENT_INTERFACE;
}

#scope_export
// Records `size` bytes at `memory` from `allocator` as live. Basic's `Memory_Debugger.check_alloc`, for a replacement
// interface to call after its own filtering.
// Sources: [@franciscozacarias/imgui-jai-presentation, Source/Engine/Flat_Pool.jai:98], [@seg4lt/jai-c-compiler, modules/Not_Basic/Arena.jai:144]
_check_alloc :: inline (allocator: Allocator, memory: *void, size: s64) {
    if Debug_Context.is_active() return;

    if memory {
        debug_record(allocator, memory, size, false, context.stack_trace);
        #if MEMORY_DEBUGGER && VISUALIZE_MEMORY_DEBUGGER && REPLACEMENT_INTERFACE == Own_Debugger_Interface vis_update_if_it_has_been_long_enough();
    }
}

// Records the allocation at `memory` as freed. Basic's `Memory_Debugger.check_free`.
// Sources: [@franciscozacarias/imgui-jai-presentation, Source/Engine/Flat_Pool.jai:102], [@seg4lt/jai-c-compiler, modules/Not_Basic/Arena.jai:149]
_check_free :: inline (allocator: Allocator, memory: *void) {
    if Debug_Context.is_active() return;

    if memory {
        debug_release(allocator, memory, false);
        #if MEMORY_DEBUGGER && VISUALIZE_MEMORY_DEBUGGER && REPLACEMENT_INTERFACE == Own_Debugger_Interface vis_update_if_it_has_been_long_enough();
    }
}

// Records that the allocation of `old_size` bytes at `old_memory` moved to `new_memory`, now `new_size` bytes. Basic's
// `Memory_Debugger.check_realloc`.
// Sources: [@ostef/modules, Common/memory.jai:67], [@seg4lt/jai-c-compiler, modules/Not_Basic/Arena.jai:155]
_check_realloc :: inline (allocator: Allocator, old_memory: *void, old_size: s64, new_memory: *void, new_size: s64) {
    if old_memory _check_free(allocator, old_memory);
    _check_alloc(allocator, new_memory, new_size);
}

// Records the heap `a` as live. Basic's `Memory_Debugger.check_create_heap`.
// Sources: [@franciscozacarias/imgui-jai-presentation, Source/Engine/Flat_Pool.jai:104], [@seg4lt/jai-c-compiler, modules/Not_Basic/Arena.jai:139]
_check_create_heap :: (a: Allocator) {
    if Debug_Context.is_active() return;
    debug_record(a, a.data, 0, true, null);
    #if MEMORY_DEBUGGER && VISUALIZE_MEMORY_DEBUGGER && REPLACEMENT_INTERFACE == Own_Debugger_Interface vis_update_if_it_has_been_long_enough();
}

// Records the heap `a` as gone. Basic's `Memory_Debugger.check_destroy_heap`.
// Sources: [@franciscozacarias/imgui-jai-presentation, Source/Engine/Flat_Pool.jai:105], [@seg4lt/jai-c-compiler, modules/Not_Basic/Arena.jai:140]
_check_destroy_heap :: (a: Allocator) {
    if Debug_Context.is_active() return;
    debug_release(a, a.data, true);
    #if MEMORY_DEBUGGER && VISUALIZE_MEMORY_DEBUGGER && REPLACEMENT_INTERFACE == Own_Debugger_Interface vis_update_if_it_has_been_long_enough();
}
#scope_export

// Sends this frame's allocation counts to the memory viewer. Call it once per frame; it does nothing
// unless `MEMORY_DEBUGGER` and `VISUALIZE_MEMORY_DEBUGGER` are both on.
// Sources: [@davidcolson/photon, source/main.jai:218], [@alecgoncharow/tinyrenderer-jai, src/main.jai:59], [@4iwen/voxerra, engine/runtime/app.jai:163]
memory_visualizer_per_frame_update :: () #expand #no_debug {
    #if MEMORY_DEBUGGER && VISUALIZE_MEMORY_DEBUGGER && REPLACEMENT_INTERFACE == Own_Debugger_Interface visualization_per_frame();
}

// Asks the allocator `a` for a new, separate heap and returns an allocator for it. Free it with
// [destroy_heap], which also frees everything allocated from it.
//
// `a` must support `.CREATE_HEAP` (see `get_capabilities`); otherwise an assert fails. The memory
// debugger tracks the heap when it is on.
//
// ```jai
// caps := get_capabilities(context.default_allocator);
// if caps & .CREATE_HEAP {
//     heap := create_heap(context.default_allocator);
//     defer destroy_heap(heap);
//     bytes := cast(*u8) alloc(64,, heap);
//     bytes[63] = 1;
// }
// ```
// Sources: [@tracemyers/ack, allocation/heap_allocator.jai:174], [@sjorsdonkers/toml-jai, examples/first.jai:6], [@dirthutgames/emberborn-voxel, src/allocators/allocators.jai:16]
create_heap :: (a: Allocator) -> Allocator {
    data := a.proc(.CREATE_HEAP, 0, 0, null, a.data);

    assert(data != null, "allocator failed to create a heap");
    result := Allocator.{ a.proc, data };

    #if MEMORY_DEBUGGER if data Memory_Debugger.check_create_heap(result);

    return result;
}

#scope_module
// Starts the debugger if it is not running yet, so it already hears of what an allocator does on its own, such as a pool
// taking its first block, while the call that led to it is still going. Does nothing when called from the debugger.
start_debugger :: () {
    if debug_initialized || Debug_Context.is_active() return;

    push_context,defer_pop;
    context.inside_memory_debugger = true;
    context.logger = runtime_support_default_logger;
    initialize_debugger();
}
#scope_export

// Frees the heap `b` from [create_heap] and everything allocated from it.
// Sources: [@weirdbirds/jay_render, gpu_heap.jai:27], [@sjorsdonkers/toml-jai, examples/first.jai:6]
destroy_heap :: (b: Allocator) {
    #if MEMORY_DEBUGGER Memory_Debugger.check_destroy_heap(b);
    b.proc(.DESTROY_HEAP, 0, 0, null, b.data);
}

#load "allocator-call.jai";

#scope_module
Debug_Context :: #import "internal/basic-context";

Allocation :: struct {
    next: *Allocation;
    previous: *Allocation;
    metadata_allocator: Allocator;
    owner: Allocator;
    owner_next: *Allocation;
    owner_previous: *Allocation;
    memory: *void;
    size: s64;
    heap: bool;
    // Memory an allocator took for itself, such as a pool's block; kept apart from the ranges it handed out.
    block: bool;
    ordinal: u64;
    exempt: bool;
    stops_ownership: bool;
    trace: *Packed_Stack_Trace;
    frame_allocations: s64;
    frame_bytes: s64;
}

debug_records: *Allocation;

Debug_Index :: #import "Hash_Table";

debug_allocations: Debug_Index.Table(*void, *Allocation);
debug_heaps: Debug_Index.Table(*void, *Allocation);
// Blocks have their own index: one can start at the same address as a range inside it.
debug_blocks: Debug_Index.Table(*void, *Allocation);
// Each owner's live ranges, as a list threaded through `owner_next`, keyed by the owner's data pointer.
debug_owners: Debug_Index.Table(*void, *Allocation);
debug_initialized: bool;
debug_ordinal: u64;
debug_baseline: u64;
debug_lock: u32;
frame_allocations: u64;
frame_allocated_bytes: u64;
frame_frees: u64;
frame_freed_bytes: u64;

// This debugger's entry in the registry of `internal/basic-context`, which tells it what allocators do on their own.
debug_hooks: Debug_Context.Debug_Hooks;

debug_record_block :: (owner: Allocator, memory: *void, size: s64) {
    debug_record(owner, memory, size, false, context.stack_trace, true);
}

debug_release_block :: (owner: Allocator, memory: *void) {
    debug_release(owner, memory, false, true);
}

debug_release_range :: (owner: Allocator, memory: *void) {
    debug_release(owner, memory, false, false, true);
}

debug_acquire :: () {
    while atomic_exchange(*debug_lock, cast(u32) 1) != 0 {}
}

debug_unlock :: () {
    atomic_store(*debug_lock, cast(u32) 0);
}

initialize_debugger :: () {
    debug_acquire();
    defer debug_unlock();
    initialize_debugger_locked();
}

initialize_debugger_locked :: () {
    if debug_initialized return;

    debug_allocations.allocator = context.default_allocator;
    debug_heaps.allocator = context.default_allocator;
    debug_blocks.allocator = context.default_allocator;
    debug_hooks = .{ acquired = debug_record_block, released = debug_release_block, released_everything = debug_release_owned, released_range = debug_release_range };
    Debug_Context.register_hooks(*debug_hooks);
    debug_owners.allocator = context.default_allocator;
    Debug_Index.table_ensure_space(*debug_allocations, 1);
    Debug_Index.table_ensure_space(*debug_heaps, 1);
    Debug_Index.table_ensure_space(*debug_blocks, 1);
    debug_initialized = true;
}

debug_index_for :: (heap: bool, block: bool) -> *Debug_Index.Table(*void, *Allocation) {
    if heap return *debug_heaps;
    if block return *debug_blocks;

    return *debug_allocations;
}

find_debug_allocation_locked :: (memory: *void, heap: bool, block := false) -> *Allocation {
    table := debug_index_for(heap, block);
    value := Debug_Index.table_find_pointer(table, memory);
    if !value return null;
    return value.*;
}

unlink_debug_allocation_locked :: (record: *Allocation) {
    if record.previous record.previous.next = record.next;
    else debug_records = record.next;
    if record.next record.next.previous = record.previous;

    if !record.heap && !record.block unlink_owned_locked(record);

    table := debug_index_for(record.heap, record.block);
    removed := Debug_Index.table_remove(table, record.memory);

    assert(removed, "memory debugger index and allocation list disagree");
    record.next = null;
    record.previous = null;
}

link_owned_locked :: (record: *Allocation) {
    head := Debug_Index.table_find_pointer(*debug_owners, record.owner.data);

    if head {
        record.owner_next = head.*;
        head.*.owner_previous = record;
        head.* = record;
    } else Debug_Index.table_add(*debug_owners, record.owner.data, record);
}

unlink_owned_locked :: (record: *Allocation) {
    if record.owner_previous record.owner_previous.owner_next = record.owner_next;
    else if record.owner_next Debug_Index.table_set(*debug_owners, record.owner.data, record.owner_next);
    else Debug_Index.table_remove(*debug_owners, record.owner.data);

    if record.owner_next record.owner_next.owner_previous = record.owner_previous;

    record.owner_next = null;
    record.owner_previous = null;
}

debug_record :: (owner: Allocator, memory: *void, size: s64, heap: bool, trace: *Stack_Trace_Node, block := false) {
    // Empty ranges need not have distinct addresses, even from a later nonempty allocation.
    // Heap records use size zero too, but their handles still have identity.
    if !heap && size == 0 return;

    push_context,defer_pop;
    context.inside_memory_debugger = true;
    context.logger = runtime_support_default_logger;
    head: Stack_Trace_Node;

    if trace {
        head = trace.*;
        trace = *head;
    }

    if !heap {
        caps := cast(Allocator_Caps) cast(u64) owner.proc(.CAPS, 0, 0, null, owner.data);
        if (caps & .HINT_I_AM_PER_FRAME_TEMPORARY_STORAGE) != 0 return;
    }

    debug_acquire();
    initialize_debugger_locked();
    record := find_debug_allocation_locked(memory, heap, block);

    if record {
        debug_unlock();
        context.assertion_failed(#location(), "memory debugger: duplicate live allocation");
        return;
    }

    if !record {
        metadata := context.default_allocator;

        record = cast(*Allocation) metadata.proc(.ALLOCATE, size_of(Allocation), 0, null, metadata.data);
        if !record {
            debug_unlock();
            context.assertion_failed(#location(), "memory debugger: metadata allocation failed");
            return;
        }

        record.* = .{};
        record.metadata_allocator = metadata;
        if !heap record.trace = raw_trace_copy(metadata, trace);

        record.next = debug_records;
        if debug_records debug_records.previous = record;

        debug_records = record;
        table := debug_index_for(heap, block);

        Debug_Index.table_add(table, memory, record);
    }

    record.owner = owner;
    record.memory = memory;
    record.size = size;
    record.heap = heap;
    record.block = block;
    if !heap && !block link_owned_locked(record);

    debug_ordinal += 1;
    record.ordinal = debug_ordinal;

    if !heap {
        record.frame_allocations = 1;
        record.frame_bytes = size;
    }

    #if VISUALIZE_MEMORY_DEBUGGER if !heap {
        frame_allocations += 1;
        frame_allocated_bytes += cast(u64) size;
    }

    #if MEMORY_DEBUGGER if !heap visualization_note_locked(record, false, size);

    debug_unlock();
}

debug_release :: (owner: Allocator, memory: *void, heap: bool, block := false, ignore_other_owners := false) {
    push_context,defer_pop;
    context.inside_memory_debugger = true;
    context.logger = runtime_support_default_logger;

    record := detach_debug_allocation(owner, memory, heap, block, ignore_other_owners);

    if !record return;

    debug_acquire();
    released := record;

    if heap released = take_owned_locked(owner, released);

    count_and_finish_release_locked(record, released);
}

// Takes the record of what `owner` holds at `memory` out of the registry and returns it, or null when there is none
// to take.
detach_debug_allocation :: inline (owner: Allocator, memory: *void, heap: bool, block: bool, ignore_other_owners: bool) -> *Allocation {
    // An allocator that ignores `.FREE` still takes its blocks back when it says so.
    if !heap && !block {
        caps := cast(Allocator_Caps) cast(u64) owner.proc(.CAPS, 0, 0, null, owner.data);
        if (caps & .FREE) == 0 return null;
    }

    debug_acquire();
    record := find_debug_allocation_locked(memory, heap, block);

    // External/raw allocations are outside this registry's instrumentation.
    if !record {
        debug_unlock();
        return null;
    }

    if record.owner.proc != owner.proc || record.owner.data != owner.data {
        debug_unlock();
        if ignore_other_owners return null;
        context.assertion_failed(#location(), "memory debugger: invalid free or allocator ownership mismatch");
        return null;
    }

    unlink_debug_allocation_locked(record);
    debug_unlock();

    return record;
}

// Reports `record` as freed, along with the rest of `released`, then drops the lock.
count_and_finish_release_locked :: inline (record: *Allocation, released: *Allocation) {
    #if VISUALIZE_MEMORY_DEBUGGER if !record.heap {
        frame_frees += 1;
        frame_freed_bytes += cast(u64) record.size;
    }

    finish_release_locked(released);
}

// Sets aside the record of a range about to be resized: the allocator may hand its address out again before the
// resize returns. Null when there is nothing to set aside. Give the result to `finish_debug_resize`.
begin_debug_resize :: (owner: Allocator, memory: *void) -> *Allocation {
    if Debug_Context.is_active() return null;

    push_context,defer_pop;
    context.inside_memory_debugger = true;
    context.logger = runtime_support_default_logger;

    return detach_debug_allocation(owner, memory, false, false, false);
}

// Forgets the record from `begin_debug_resize` when the range was resized, and puts it back when the resize failed.
finish_debug_resize :: (record: *Allocation, resized: bool) {
    if !record return;

    push_context,defer_pop;
    context.inside_memory_debugger = true;
    context.logger = runtime_support_default_logger;
    debug_acquire();

    if resized {
        count_and_finish_release_locked(record, record);
        return;
    }

    link_debug_allocation_locked(record);
    debug_unlock();
}

link_debug_allocation_locked :: (record: *Allocation) {
    record.next = debug_records;
    if debug_records debug_records.previous = record;

    debug_records = record;
    Debug_Index.table_add(debug_index_for(record.heap, record.block), record.memory, record);
    if !record.heap && !record.block link_owned_locked(record);
}

// Unlinks every live range `owner` holds onto the front of `released` and returns the new head. Costs the number
// of ranges the owner holds, whatever else is live. An owner whose proc differs but whose data matches is skipped.
take_owned_locked :: (owner: Allocator, released: *Allocation) -> *Allocation {
    head := Debug_Index.table_find_pointer(*debug_owners, owner.data);
    if !head return released;

    allocation := head.*;

    while allocation {
        next := allocation.owner_next;

        if allocation.owner.proc == owner.proc {
            unlink_debug_allocation_locked(allocation);
            allocation.next = released;
            released = allocation;

            #if VISUALIZE_MEMORY_DEBUGGER {
                frame_frees += 1;
                frame_freed_bytes += cast(u64) allocation.size;
            }
        }

        allocation = next;
    }

    return released;
}

// Forgets every live range `owner` has handed out, as when a bump allocator resets or shuts down. Ranges handed out
// afterwards are tracked as new ones.
debug_release_owned :: (owner: Allocator) {
    push_context,defer_pop;
    context.inside_memory_debugger = true;
    context.logger = runtime_support_default_logger;

    if owner.data == null {
        context.assertion_failed(#location(), "memory debugger: releasing every range needs an allocator with instance data");
        return;
    }

    debug_acquire();
    released := take_owned_locked(owner, null);

    finish_release_locked(released);
}

// Reports the unlinked records to the visualizer, drops the lock and frees their metadata.
finish_release_locked :: (list: *Allocation) {
    released := list;
    event_record := released;

    while event_record {
        #if MEMORY_DEBUGGER if !event_record.heap visualization_note_locked(event_record, true, event_record.size);
        event_record = event_record.next;
    }

    debug_unlock();

    while released {
        next := released.next;
        metadata := released.metadata_allocator;

        raw_trace_free(metadata, released.trace);
        metadata.proc(.FREE, 0, size_of(Allocation), released, metadata.data);
        released = next;
    }
}
