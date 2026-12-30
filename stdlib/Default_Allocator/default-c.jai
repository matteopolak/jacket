// The allocator procedure, backed by the C runtime's `malloc`. It handles `.ALLOCATE`, `.RESIZE` and `.FREE`, and returns null when memory runs out. It has no heaps: `.CREATE_HEAP` fails the program.
//
// ```jai
// memory := cast(*u8) allocator_proc(.ALLOCATE, 8, 0, null, null);
// memory[0] = 1;
// allocator_proc(.FREE, 0, 8, memory, null);
// ```
// Sources: [@gmoshkin/log_viewer, main.jai:5380], [@mulej/jai_pico, src/modules/Runtime_Support.jai:297]
allocator_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, allocator_data: *void) -> *void {
    if mode == .ALLOCATE {
        return tagged(obtain_contents(size, PREFIX), size);
    }

    if mode == .RESIZE {
        if !old_memory return tagged(obtain_contents(size, PREFIX), size);
        if !is_tagged(old_memory) || old_size < 0 || old_size > size_slot(old_memory).* return refuse_foreign_pointer();
        return tagged(regrow_contents(old_memory, size, PREFIX), size);
    }

    if mode == .FREE {
        if !old_memory return null;
        if !is_tagged(old_memory) || old_size < 0 || old_size > size_slot(old_memory).* return refuse_foreign_pointer();

        untag(old_memory);
        release_contents(old_memory);

        return null;
    }

    #if OS == .MACOS || OS == .IOS {
        if mode == .IS_THIS_YOURS return cast(*void) cast(u64) owns(old_memory);
    }

    if mode == .CAPS {
        if old_memory {
            (cast(*string) old_memory).* = "Default_Allocator C fallback";
        }

        // Only macOS can tell whether the C allocator owns an address without reading it.
        #if OS == .MACOS || OS == .IOS {
            return cast(*void) cast(u64) (Allocator_Caps.MULTIPLE_THREADS | .FREE | .ACTUALLY_RESIZE | .HINT_I_AM_A_GENERAL_HEAP_ALLOCATOR | .IS_THIS_YOURS);
        } else {
            return cast(*void) cast(u64) (Allocator_Caps.MULTIPLE_THREADS | .FREE | .ACTUALLY_RESIZE | .HINT_I_AM_A_GENERAL_HEAP_ALLOCATOR);
        }
    }

    if mode == .STARTUP || mode == .SHUTDOWN || mode == .THREAD_START || mode == .THREAD_STOP return null;

    if mode == .CREATE_HEAP {
        context.assertion_failed(#location, "this target's Default_Allocator has no heaps; check get_capabilities for .CREATE_HEAP before create_heap");

        return null;
    }

    // Not `assert`: that is declared under Basic's `ENABLE_ASSERT`, and a program can compute that argument
    // with a `#run` that allocates through this allocator.
    context.assertion_failed(#location, "unsupported C fallback allocator mode");

    return null;
}

// Does nothing here; the C allocator has no lock to reset after a `fork`.
// Sources: [@goldhorizon/focal, src/build_system_unix.jai:199], [@52gearsent-svg/focus, src/build_system_unix.jai:199], [@buzzwordchief/focus, src/build_system_unix.jai:199]
unsafe_reset :: inline () {}

// Nothing to set up: `malloc` needs no heap of its own. Returns false, as a call that found the allocator ready does.
// Sources: [@dmitrii-konarev/vk-engine, Source/Core/loader.jai:162]
initialize_if_needed :: inline () -> did_init: bool {
    return false;
}

// The token of the default heap; `null` here, where the C runtime owns the one heap.
// Sources: [@ostef/vk-engine, Source/Core/loader.jai:227]
allocator_default_heap: *void;

#scope_file
#import "Basic";

// Room for the three words kept before the contents, rounded up so the contents stay malloc-aligned: the size, the tag, then the word aligned-blocks.jai keeps.
PREFIX :: 32;

// Every block this allocator hands out carries a tag in the word 16 bytes before its contents:
// this value mixed with the contents' address. A pointer that never came from here (a local, a
// global, memory from another allocator) or was already freed does not carry it, so a free or
// resize of one is refused before it reaches `free` and corrupts the heap. The word is inside the
// block's own prefix, and the region word next to it is read for every block anyway. The word
// before the tag holds the size the block was last allocated or resized to, so a free or resize
// that claims more than that is refused too.
TAG :: 0x4a41434b45544231;

tag_slot :: (contents: *void) -> *u64 {
    return cast(*u64) (cast(*u8) contents - 16);
}

size_slot :: (contents: *void) -> *s64 {
    return cast(*s64) (cast(*u8) contents - 24);
}

tagged :: (contents: *void, size: s64) -> *void {
    if contents {
        tag_slot(contents).* = TAG ^ cast(u64) contents;
        size_slot(contents).* = size;
    }

    return contents;
}

is_tagged :: (contents: *void) -> bool {
    return tag_slot(contents).* == TAG ^ cast(u64) contents;
}

untag :: (contents: *void) {
    tag_slot(contents).* = 0;
}

#if OS == .MACOS || OS == .IOS {
    // Whether `contents` is a live block this allocator handed out. A block's malloc region starts 32 to 80 bytes
    // before its contents, so the candidates are checked with malloc's own bookkeeping before the block's tag is read.
    owns :: (contents: *void) -> bool {
        if !contents return false;

        for step: 0..3 {
            region := cast(*void) (cast(u64) contents - cast(u64) (PREFIX + 16 * step));

            if is_block_of_region(contents, region) && is_tagged(contents) return true;
        }

        return false;
    }
}

// The caller handed over something that is not a live block. Nothing is released; it gets the report and null.
refuse_foreign_pointer :: () -> *void {
    if ENABLE_ASSERTS context.assertion_failed(#location, "Default_Allocator received an invalid pointer or source extent");

    return null;
}
