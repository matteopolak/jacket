// test: only(.MACOS,.LINUX,.WINDOWS)
// The leak report's scans read pointer-aligned words only. A read at any other byte joins halves of two
// neighbouring words, and on a 32-bit CPU such a value can fall in the heap and hide a real leak.
#import "Basic";
D :: #import "Basic"()(MEMORY_DEBUGGER = true, VISUALIZE_MEMORY_DEBUGGER = false);

storage: [64] u8;

leaks_in :: (report: D.Leak_Report) -> (count: s64, children: s64) {
    count: s64;
    children: s64;

    for summary: report.sorted_summaries {
        count += summary.count;
        children += summary.child_count;
    }

    return count, children;
}

// The first address in `storage` that is `offset` bytes past a pointer boundary.
slot :: (offset: s64) -> *u8 {
    past := cast(s64) storage.data % size_of(*void);
    return storage.data + (size_of(*void) - past) % size_of(*void) + offset;
}

globals :: () {
    lost := D.alloc(24);

    for offset: 0..size_of(*void) - 1 {
        memset(storage.data, 0, storage.count);
        memcpy(slot(offset), *lost, size_of(*void));

        report := D.make_leak_report();
        count := leaks_in(report);
        want := ifx offset == 0 then 0 else 1;

        assert(count == want, "offset %: % leaks, want %", offset, count, want);
        D.deinit(*report);
    }

    memset(storage.data, 0, storage.count);
    D.free(lost);
}

ownership :: () {
    holder := cast(*u8) D.alloc(4 * size_of(*void));
    child := D.alloc(24);

    for offset: 0..size_of(*void) - 1 {
        memset(holder, 0, 4 * size_of(*void));
        memcpy(holder + offset, *child, size_of(*void));

        report := D.make_leak_report(.{ scan_global_memory_to_remove_leaks = false });
        count, children := leaks_in(report);
        want := ifx offset == 0 then 1 else 0;

        assert(children == want && count == 2 - want, "offset %: % leaks and % children, want % children", offset, count, children, want);
        D.deinit(*report);
    }

    D.free(child);
    D.free(holder);
}

main :: () {
    globals();
    ownership();
    print("ok\n");
}

// Ours: which words the memory debugger's leak scan reads
//= stdout
//| ok
