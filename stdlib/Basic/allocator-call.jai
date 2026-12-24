#scope_module
allocator_call :: inline (allocator: Allocator, mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void) -> *void {
    #if MEMORY_DEBUGGER {
        start_debugger();
        if mode == .FREE && old_memory Memory_Debugger.check_free(allocator, old_memory);

        // A resize frees the old block before it returns, when another thread may already be given that address, so
        // Basic's debugger has to let go of it first. A replacement interface hears only of resizes that succeed.
        #if REPLACEMENT_INTERFACE == Own_Debugger_Interface {
            held: *Allocation;
            if mode == .RESIZE && old_memory held = begin_debug_resize(allocator, old_memory);
        }
    }

    result := allocator.proc(mode, size, old_size, old_memory, allocator.data);

    #if MEMORY_DEBUGGER {
        #if REPLACEMENT_INTERFACE == Own_Debugger_Interface {
            finish_debug_resize(held, result != null);
        } else {
            if mode == .RESIZE && old_memory && result Memory_Debugger.check_free(allocator, old_memory);
        }

        if (mode == .ALLOCATE || mode == .RESIZE) && result Memory_Debugger.check_alloc(allocator, result, size);
    }

    return result;
}
