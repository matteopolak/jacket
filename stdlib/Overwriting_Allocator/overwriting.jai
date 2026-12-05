#import "Basic";

// The state of an overwriting allocator: the allocator it wraps, a record of live allocations and the fill byte.
// Sources: [@jblow-stream-2023-12-18-game-n-compiler, 2:34:08], [@jblow-stream-2022-08-03-counter-strike-watch-party, 0:06:50]
Overwriting_Allocator :: struct {
    base_allocator: Allocator;
    table: H.Table(*void, u64);
    overwrite_byte: u8;
    mutex: Lock;
}

// Returns an allocator that wraps `base_allocator` (the current allocator when unset) and fills memory with `overwrite_byte` when it is allocated and again when it is freed, so reads of uninitialized or freed memory show an obvious pattern. Freeing a pointer it did not hand out, or twice, is reported. Free it with [deinit_overwriting_allocator].
//
// ```jai
// allocator := get_overwriting_allocator();
// memory := cast(*u8) allocator.proc(.ALLOCATE, 4, 0, null, allocator.data);
// assert(memory[0] == 0xcd);
// memory[0] = 1;
// allocator.proc(.FREE, 0, 4, memory, allocator.data);
// deinit_overwriting_allocator(allocator);
// ```
// Sources: [@onelivesleft/magispell, spellcheck.jai:88]
get_overwriting_allocator :: (base_allocator: Allocator = .{}, overwrite_byte: u8 = 0xcd) -> Allocator {
    base := base_allocator;
    if !base.proc base = context.allocator;

    assert(base.proc != null && base.proc != overwriting_allocator_proc, "recursive overwriting allocator base");
    wrapper := cast(*Overwriting_Allocator) base.proc(.ALLOCATE, size_of(Overwriting_Allocator), 0, null, base.data);

    assert(wrapper != null, "overwriting allocator metadata allocation failed");
    wrapper.* = .{};
    wrapper.base_allocator = base;
    wrapper.table.allocator = base;
    wrapper.overwrite_byte = overwrite_byte;
    lock_init(*wrapper.mutex);

    return .{ overwriting_allocator_proc, wrapper };
}

// Frees an allocator made by [get_overwriting_allocator], along with its records. Memory still allocated from it is not freed.
deinit_overwriting_allocator :: (a: Allocator) {
    assert(a.proc == overwriting_allocator_proc && a.data != null);
    wrapper := cast(*Overwriting_Allocator) a.data;
    base := wrapper.base_allocator;

    deinit(wrapper);
    base.proc(.FREE, 0, size_of(Overwriting_Allocator), wrapper, base.data);
}

// Releases the bookkeeping of an [Overwriting_Allocator] that was set up by hand. [deinit_overwriting_allocator] does this and frees the allocator.
deinit :: (ua: *Overwriting_Allocator) {
    lock_acquire(*ua.mutex);
    H.deinit(*ua.table);
    lock_release(*ua.mutex);
    lock_destroy(*ua.mutex);
}

#scope_module
// The allocator procedure; use it through the `Allocator` from [get_overwriting_allocator].
overwriting_allocator_proc :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    if mode == .CAPS {
        if old_memory {
            (cast(*string) old_memory).* = "Overwriting_Allocator";
        }

        return cast(*void) cast(u64) (Allocator_Caps.MULTIPLE_THREADS | .FREE | .HINT_I_AM_A_DEBUG_ALLOCATOR);
    }

    wrapper := cast(*Overwriting_Allocator) allocator_data;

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
#scope_export

#scope_file
H :: #import "Hash_Table";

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

allocate :: (wrapper: *Overwriting_Allocator, bytes: s64) -> *void {
    base := wrapper.base_allocator;
    memory := base.proc(.ALLOCATE, bytes, 0, null, base.data);

    if !memory return null;

    memset(memory, wrapper.overwrite_byte, bytes);
    H.table_add(*wrapper.table, memory, cast(u64) bytes);

    return memory;
}

require_size :: (wrapper: *Overwriting_Allocator, memory: *void) -> u64 {
    found, size := H.table_find(*wrapper.table, memory);
    if !found {
        context.logger("invalid or previously freed overwriting-allocator pointer\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        assert(false, "invalid overwriting-allocator pointer");
    }

    return size;
}

release :: (wrapper: *Overwriting_Allocator, memory: *void, bytes: u64) {
    memset(memory, wrapper.overwrite_byte, cast(s64) bytes);
    removed := H.table_remove(*wrapper.table, memory);

    assert(removed);
    base := wrapper.base_allocator;

    base.proc(.FREE, 0, cast(s64) bytes, memory, base.data);
}
