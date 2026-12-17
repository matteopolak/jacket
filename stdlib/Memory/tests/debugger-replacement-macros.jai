// A replacement for Basic's memory debugger may write its hooks as macros that skip some allocators and pass the rest on
// to Basic's own `_check_*` hooks, and may add `check_realloc`.
#import "Basic"()(MEMORY_DEBUGGER = true, REPLACEMENT_INTERFACE = Filtering, VISUALIZE_MEMORY_DEBUGGER = false);

skipped: int;
passed: int;

ignored_allocator :: (mode: Allocator_Mode, requested_size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    return context.default_allocator.proc(mode, requested_size, old_size, old_memory, context.default_allocator.data);
}

Filtering :: struct {
    check_alloc :: custom_check_alloc;
    check_free :: custom_check_free;
    check_realloc :: custom_check_realloc;
    check_create_heap :: _check_create_heap;
    check_destroy_heap :: _check_destroy_heap;

    custom_check_alloc :: inline (allocator: Allocator, memory: *void, size: s64) #expand {
        if allocator.proc == ignored_allocator {
            skipped += 1;
            return;
        }

        passed += 1;
        _check_alloc(allocator, memory, size);
    }

    custom_check_free :: inline (allocator: Allocator, memory: *void) #expand {
        if allocator.proc == ignored_allocator return;
        _check_free(allocator, memory);
    }

    custom_check_realloc :: inline (allocator: Allocator, old_memory: *void, old_size: s64, new_memory: *void, new_size: s64) #expand {
        if allocator.proc == ignored_allocator return;
        _check_realloc(allocator, old_memory, old_size, new_memory, new_size);
    }
}

main :: () {
    memory := alloc(16);

    assert(passed == 1 && skipped == 0);

    memory = realloc(memory, 32, 16);
    assert(passed == 2);
    free(memory);

    push_context {
        context.allocator = .{ ignored_allocator, null };
        hidden := alloc(8);

        assert(skipped == 1 && passed == 2);
        free(hidden);
    }

    // Basic's own hooks accept the same call a replacement forwards.
    Memory_Debugger.check_realloc(context.allocator, null, 0, null, 0);
    print("ok\n");
}

// Ours: Jacket memory debugger hooks
//= stdout
//| ok
