// The world owns the resizable arrays inside its components. `add` stores copies of them, so the
// value passed in stays the caller's, and the world frees its copies when the component is removed
// or overwritten and when the entity or the world goes. Change an array through the pointer `get`
// returns, never through a copy of the component. Arrays nested in structs, fixed arrays and
// variants count; pointers, slices and strings are borrowed.

// Gives every resizable array inside a value that was copied byte for byte storage of its own, from
// the array's allocator, or from `allocator` when it names none or `keep_allocators` is off.
own_arrays :: (info: *Type_Info, data: *u8, allocator: Allocator, keep_allocators := true) {
    if info.type == {
        case .STRUCT;
            struct_info := cast(*Type_Info_Struct) info;
            for member: struct_info.members {
                if member.flags & .CONSTANT || member.flags & .OVERLAY || !member.type continue;
                own_arrays(member.type, data + member.offset_in_bytes, allocator, keep_allocators);
            }
        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;
            if array_info.array_type == .VIEW return; // a slice borrows its elements

            element := array_info.element_type;
            count := array_info.array_count;
            first := data;

            if array_info.array_type != .FIXED {
                raw := cast(*Raw_Resizable) data;
                size := raw.count * element.runtime_size;
                memory: *u8;

                if !keep_allocators || !raw.allocator.proc raw.allocator = allocator;

                if size {
                    memory = alloc(size,, raw.allocator);
                    memcpy(memory, raw.data, size);
                }

                raw.data = memory;
                raw.allocated = raw.count;
                count = raw.count;
                first = memory;
            }

            for 0..count - 1 own_arrays(element, first + it * element.runtime_size, allocator, keep_allocators);
        case .VARIANT;
            own_arrays((cast(*Type_Info_Variant) info).variant_of, data, allocator, keep_allocators);
        case; // other types hold no arrays
    }
}

// Frees every resizable array inside a value that owns them, and leaves them empty.
free_arrays :: (info: *Type_Info, data: *u8) {
    if info.type == {
        case .STRUCT;
            struct_info := cast(*Type_Info_Struct) info;
            for member: struct_info.members {
                if member.flags & .CONSTANT || member.flags & .OVERLAY || !member.type continue;
                free_arrays(member.type, data + member.offset_in_bytes);
            }
        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;
            if array_info.array_type == .VIEW return;

            element := array_info.element_type;

            if array_info.array_type == .FIXED {
                for 0..array_info.array_count - 1 free_arrays(element, data + it * element.runtime_size);
                return;
            }

            raw := cast(*Raw_Resizable) data;

            for 0..raw.count - 1 free_arrays(element, raw.data + it * element.runtime_size);

            // An array with no allocator never allocated: it views memory it does not own.
            if raw.data && raw.allocator.proc Basic.free(raw.data,, raw.allocator);

            raw.count = 0;
            raw.data = null;
            raw.allocated = 0;
        case .VARIANT;
            free_arrays((cast(*Type_Info_Variant) info).variant_of, data);
        case; // other types hold no arrays
    }
}

// Whether values of this type can own resizable arrays.
holds_arrays :: (info: *Type_Info) -> bool {
    if info.type == {
        case .STRUCT;
            struct_info := cast(*Type_Info_Struct) info;
            for member: struct_info.members {
                if member.flags & .CONSTANT || member.flags & .OVERLAY || !member.type continue;
                if holds_arrays(member.type) return true;
            }
        case .ARRAY;
            array_info := cast(*Type_Info_Array) info;
            if array_info.array_type == .RESIZABLE return true;

            return array_info.array_type == .FIXED && holds_arrays(array_info.element_type);
        case .VARIANT;
            return holds_arrays((cast(*Type_Info_Variant) info).variant_of);
        case; // other types hold no arrays
    }

    return false;
}

#scope_module

// The memory of a `[] T` (and the start of a `[..] T`).
Raw_Array :: struct {
    count: s64;
    data: *u8;
}

// The memory of a `[..] T`.
Raw_Resizable :: struct {
    count: s64;
    data: *u8;
    allocated: s64;
    allocator: Allocator;
}

#scope_file

Basic :: #import "Basic";
