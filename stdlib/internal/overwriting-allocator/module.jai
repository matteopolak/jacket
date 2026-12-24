#import "Basic";
H :: #import "Hash_Table";

// The state of an overwriting allocator: the allocator it wraps, a record of live allocations and the fill byte.
Wrapper :: struct {
    base_allocator: Allocator;
    table: H.Table(*void, u64);
    overwrite_byte: u8;
    mutex: Lock;
}

// Returns the allocator that wraps `base_allocator` (the current allocator when unset) and fills with `overwrite_byte`.
make :: (base_allocator: Allocator, overwrite_byte: u8) -> Allocator {
    base := base_allocator;
    if !base.proc base = context.allocator;

    assert(base.proc != null && base.proc != fill_allocator_proc, "recursive overwriting allocator base");
    // The records come from the default allocator: a reset of the base must not take them.
    records := context.default_allocator;
    wrapper := cast(*Wrapper) records.proc(.ALLOCATE, size_of(Wrapper), 0, null, records.data);

    assert(wrapper != null, "overwriting allocator metadata allocation failed");
    wrapper.* = .{};
    wrapper.base_allocator = base;
    wrapper.table.allocator = records;
    wrapper.overwrite_byte = overwrite_byte;
    lock_init(*wrapper.mutex);

    return .{ fill_allocator_proc, wrapper };
}

// The allocator procedure behind an `Allocator` from `make`.
fill_allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    if mode == .CAPS {
        if old_memory {
            (cast(*string) old_memory).* = "Overwriting_Allocator";
        }

        return cast(*void) cast(u64) (Allocator_Caps.MULTIPLE_THREADS | .FREE | .HINT_I_AM_A_DEBUG_ALLOCATOR);
    }

    wrapper := cast(*Wrapper) allocator_data;

    assert(wrapper != null);
    lock_acquire(*wrapper.mutex);
    defer lock_release(*wrapper.mutex);

    if mode == .ALLOCATE {
        assert(requested_size >= 0);
        return allocate(wrapper, requested_size);
    }

    if mode == .RESIZE {
        assert(requested_size >= 0 && old_size >= 0);
        if !old_memory return allocate(wrapper, requested_size);

        recorded := require_size(wrapper, old_memory);

        assert(cast(u64) old_size <= recorded, "resize source extent exceeds its recorded allocation");
        fresh := allocate(wrapper, requested_size);
        if !fresh return null;

        memcpy(fresh, old_memory, min(old_size, requested_size));
        release(wrapper, old_memory, recorded);

        return fresh;
    }

    if mode == .FREE {
        if old_memory release(wrapper, old_memory, require_size(wrapper, old_memory));
        return null;
    }

    if mode == .STARTUP || mode == .SHUTDOWN || mode == .THREAD_START || mode == .THREAD_STOP {
        base := wrapper.base_allocator;
        return base.proc(mode, requested_size, old_size, old_memory, base.data);
    }

    assert(false, "unsupported overwriting allocator mode");

    return null;
}

// Wasm builds are single-threaded, so the lock there is a no-op.
#if OS == .WASM {
    Lock :: struct {}
    lock_init :: (lock: *Lock) {}
    lock_acquire :: (lock: *Lock) {}
    lock_release :: (lock: *Lock) {}
    lock_destroy :: (lock: *Lock) {}
} else {
    T :: #import "Thread";

    Lock :: T.Mutex;

    lock_init :: (lock: *Lock) {
        T.init(lock);
    }

    lock_acquire :: (lock: *Lock) {
        T.lock(lock);
    } @Locks

    lock_release :: (lock: *Lock) {
        T.unlock(lock);
    } @Unlocks

    lock_destroy :: (lock: *Lock) {
        T.destroy(lock);
    }
}

allocate :: (wrapper: *Wrapper, bytes: s64) -> *void {
    base := wrapper.base_allocator;
    memory := base.proc(.ALLOCATE, bytes, 0, null, base.data);

    if !memory return null;

    memset(memory, wrapper.overwrite_byte, bytes);
    // Replaces the record a reset of the base left behind.
    H.table_set(*wrapper.table, memory, cast(u64) bytes);

    return memory;
}

require_size :: (wrapper: *Wrapper, memory: *void) -> u64 {
    found, size := H.table_find(*wrapper.table, memory);
    if !found {
        context.logger("invalid or previously freed overwriting-allocator pointer\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        assert(false, "invalid overwriting-allocator pointer");
    }

    return size;
}

release :: (wrapper: *Wrapper, memory: *void, bytes: u64) {
    memset(memory, wrapper.overwrite_byte, cast(s64) bytes);
    removed := H.table_remove(*wrapper.table, memory);

    assert(removed);
    base := wrapper.base_allocator;

    base.proc(.FREE, 0, cast(s64) bytes, memory, base.data);
}
