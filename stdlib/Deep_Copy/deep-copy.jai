#import "Basic";

Trace :: #import "internal/deep-copy-trace";

#scope_export
// Copies `value` and everything it points to, and returns the copy (null for null). Pointers that
// appear more than once are copied once, so shared and cyclic data keeps its shape; the elements of a fixed array are
// copied like any other member. A reference that
// needs more bytes than the copy already made from its address holds (a longer view, or a struct
// that starts with an already copied one) gets a longer copy of its own, separate from the shorter
// one. The copy is allocated with `context.allocator`. Data may be nested to any depth: the values
// still to be visited are kept in a list, not on the stack.
//
// - preallocated_root: memory to build the copy of `value` in, instead of a new allocation.
// - pointer_map: shares the record of copied pointers across calls.
//
// ```jai
// Node :: struct {
//     value: s64;
//     next: *Node;
// }
// tail := Node.{ 2, null };
// head := Node.{ 1, *tail };
// copy := Deep_Copy(*head, .{});
// assert(copy != *head && copy.next != *tail && copy.next.value == 2);
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 0:46:24], [@jblow-stream-2020-01-08-programming-compiler-stuff, 1:41:52], [@jblow-2018-09-20-game-engine-programming-animation-graph-features, 2:23:31]
Deep_Copy :: (value: *$T, config: Deep_Copy_Config, preallocated_root: *void = null, pointer_map: *Pointer_Map = null, loc := #caller_location) -> *T {
    if !value return null;

    started := monotonic_seconds();

    defer record_elapsed(monotonic_seconds() - started);
    local_map: Pointer_Map;
    map := pointer_map;

    if !map map = *local_map;

    defer if !pointer_map H.deinit(*local_map.table);

    work: [..] Pending;

    defer array_free(work);

    root := clone_object(value, type_info(T), preallocated_root, map, *work, 1, loc);

    while work.count {
        next := pop(*work);

        // The rest of a run of elements waits below everything this element leads to.
        if next.following > 0 {
            size := next.info.runtime_size;
            array_add(*work, .{ cast(*u8) next.target + size, cast(*u8) next.source + size, next.info, next.following - 1, next.depth });
        }

        copy_value(next, map, *work, config, loc);
    }

    return cast(*T) root;
}

#scope_file

// Allocators promise 16 byte alignment; a struct aligned further is checked.
check_copy_alignment :: (memory: *void, info: *Type_Info) {
    if info.type != .STRUCT return;

    alignment := cast(u64) (cast(*Type_Info_Struct) info).alignment;

    if alignment > 16 assert(cast(u64) memory % alignment == 0, "the allocator returned storage for % that is not % byte aligned; use one that aligns that far", (cast(*Type_Info_Struct) info).name, alignment);
}

H :: #import "Hash_Table";

// A value whose bytes are already in `target`, with what it refers to still to be copied.
Pending :: struct {
    target: *void;
    source: *void;
    info: *Type_Info;
    following: s64; // Elements of the same type right after this one.
    depth: s64;
}

clone_object :: (source: *void, info: *Type_Info, preallocated: *void, map: *Pointer_Map, work: *[..] Pending, depth: s64, loc: Source_Code_Location) -> *void {
    if !source return null;

    assert(info != null && info.runtime_size >= 0);

    existing := copy_of(map, source, info.runtime_size);
    if existing {
        assert(!preallocated || preallocated == existing, "conflicting Deep_Copy preallocated root at %:%", loc.fully_pathed_filename, loc.line_number);
        return existing;
    }

    target := preallocated;
    if !target target = alloc(max(cast(s64) 1, info.runtime_size));

    assert(target != null, "Deep_Copy allocation failed");
    check_copy_alignment(target, info);
    assert(target != source, "Deep_Copy requires distinct source and destination");

    if info.type == .STRUCT {
        alignment := (cast(*Type_Info_Struct) info).alignment;
        assert(alignment > 0 && cast(u64) target % cast(u64) alignment == 0, "Deep_Copy invalid reflected alignment % for %", alignment, (cast(*Type_Info_Struct) info).name);
    }

    record_copy(map, source, target, info.runtime_size);
    memcpy(target, source, info.runtime_size);
    array_add(work, .{ target, source, info, 0, depth });

    return target;
}

copy_value :: (pending: Pending, map: *Pointer_Map, work: *[..] Pending, config: Deep_Copy_Config, loc: Source_Code_Location) {
    target, source, info := pending.target, pending.source, pending.info;
    depth := pending.depth;

    record_visit(depth);

    defer {
        #if DC_DEBUG {
            lock_statistics();
            defer unlock_statistics();
            Trace.visit_depth -= depth;
        }
    }

    #if DC_DEBUG && DEBUG_PRINT print("Deep_Copy depth % kind %\n", Trace.visit_depth, cast(s64) info.type);

    if info.type == .STRING {
        input := (cast(*string) source).*;

        assert(input.count >= 0 && (input.count == 0 || input.data != null));
        output: string;
        if config.string_mapper_proc output = config.string_mapper_proc(input, config.string_mapper_data);
        else {
            if input.count > 0 {
                prior := copy_of(map, input.data, input.count);
                if prior output = .{ input.count, cast(*u8) prior };
                else {
                    output = copy_string(input);
                    record_copy(map, input.data, output.data, input.count);
                }
            }
        }

        (cast(*string) target).* = output;
    } else if info.type == .POINTER {
        pointer := cast(*Type_Info_Pointer) info;
        if config.follow_struct_pointers && pointer.pointer_to.type == .STRUCT {
            original := (cast(**void) source).*;
            (cast(**void) target).* = clone_object(original, pointer.pointer_to, null, map, work, depth + 1, loc);
        }
    } else if info.type == .ARRAY {
        copy_array(target, source, cast(*Type_Info_Array) info, map, work, depth + 1);
    } else if info.type == .STRUCT {
        structure := cast(*Type_Info_Struct) info;

        assert((structure.textual_flags & .UNION) == 0, "Deep_Copy does not support overlapping unions");

        // Pushed last to first, so they are visited in declaration order.
        for < member: structure.members {
            if (member.flags & (.CONSTANT | .IMPORTED | .OVERLAY)) != 0 continue;
            assert(member.type != null && member.offset_in_bytes >= 0 && member.offset_in_bytes <= info.runtime_size);
            assert(member.type.runtime_size >= 0 && member.type.runtime_size <= info.runtime_size - member.offset_in_bytes);
            array_add(work, .{ cast(*u8) target + member.offset_in_bytes, cast(*u8) source + member.offset_in_bytes, member.type, 0, depth + 1 });
        }
    } else {
        assert(info.type == .INTEGER || info.type == .FLOAT || info.type == .BOOL ||
               info.type == .ENUM || info.type == .PROCEDURE || info.type == .TYPE || info.type == .VOID,
               "Deep_Copy does not support this reflected value kind: %", cast(s64) info.type);
    }
}

copy_array :: (target: *void, source: *void, info: *Type_Info_Array, map: *Pointer_Map, work: *[..] Pending, depth: s64) {
    // The elements of a fixed array are part of the value, so their bytes are in `target` already.
    if info.array_type == .FIXED {
        if info.array_count > 0 array_add(work, .{ target, source, info.element_type, info.array_count - 1, depth });
        return;
    }

    original := cast(*Array_View_64) source;
    output := cast(*Array_View_64) target;
    capacity := original.count;

    assert(capacity >= 0);

    if info.array_type == .RESIZABLE {
        dynamic_source := cast(*Resizable_Array) source;
        dynamic_target := cast(*Resizable_Array) target;

        capacity = dynamic_source.allocated;
        assert(capacity >= original.count);
        dynamic_target.allocator = context.allocator;
    }

    element_size := info.element_type.runtime_size;

    assert(element_size > 0 && capacity <= 0x7fffffffffffffff / element_size);

    if capacity == 0 {
        output.data = null;
        return;
    }

    assert(original.data != null);
    bytes := capacity * element_size;
    prior := copy_of(map, original.data, bytes);

    if prior {
        output.data = cast(*u8) prior;
        return;
    }

    storage := cast(*u8) alloc(bytes);

    assert(storage != null, "Deep_Copy array allocation failed");
    check_copy_alignment(storage, info.element_type);
    record_copy(map, original.data, storage, bytes);
    output.data = storage;
    memcpy(storage, original.data, bytes);

    if original.count > 0 array_add(work, .{ storage, original.data, info.element_type, original.count - 1, depth });
}

// The copy already made from `source`, when it holds at least `bytes`.
copy_of :: (map: *Pointer_Map, source: *void, bytes: s64) -> *void {
    made := H.table_find_pointer(*map.table, source);
    if !made || made.bytes < bytes return null;

    return made.copy;
}

// Later references to `source` share `copy`, the longest one made so far.
record_copy :: (map: *Pointer_Map, source: *void, copy: *void, bytes: s64) {
    H.table_set(*map.table, source, .{ copy = copy, bytes = bytes });
}

statistics_lock: s32;

lock_statistics :: () {
    acquired := compare_and_swap(*statistics_lock, cast(s32) 0, cast(s32) 1);
    while !acquired acquired = compare_and_swap(*statistics_lock, cast(s32) 0, cast(s32) 1);
}

unlock_statistics :: () {
    released := compare_and_swap(*statistics_lock, cast(s32) 1, cast(s32) 0);
    assert(released);
}

record_visit :: (depth: s64) {
    lock_statistics();
    defer unlock_statistics();
    helper_count += 1;

    #if DC_DEBUG Trace.visit_depth += depth;
}

record_elapsed :: (seconds: float64) {
    assert(seconds >= 0, "Deep_Copy timer moved backwards");
    lock_statistics();
    defer unlock_statistics();
    time_total += seconds;
}

timer_failure :: () {
    // A failed clock cannot yield a valid duration, including with optional
    // assertions disabled or a returning user assertion handler.
    context.assertion_failed(#location(), "Deep_Copy monotonic timer failed");
    Timer_Libc.c_abort();
}

Timer_Libc :: #import "internal/libc";

monotonic_seconds :: () -> float64 {
    seconds, ok := to_float64_seconds(current_time_monotonic());
    if !ok timer_failure();
    return seconds;
}
