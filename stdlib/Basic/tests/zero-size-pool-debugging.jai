// test: only(.MACOS,.LINUX,.WINDOWS)
#import "Basic";
D :: #import "Basic"()(MEMORY_DEBUGGER = true, VISUALIZE_MEMORY_DEBUGGER = false);
F :: #import "Flat_Pool";
Virtual_Memory :: #import "internal/allocation/virtual-memory";

exercise :: () {
    pool: F.Flat_Pool;

    defer F.fini(*pool);
    push_allocator(Allocator.{ F.flat_pool_allocator_proc, *pool });

    first := D.copy_string("");
    second := D.copy_string("");
    text := D.copy_string("abc");

    assert(first.count == 0 && second.count == 0 && text == "abc");
    assert(first.data == text.data && second.data == text.data);

    empty := D.alloc(0);
    resized := D.realloc(empty, 8, 0);

    assert(empty == resized);
    memset(resized, 0, 8);

    report := D.make_leak_report(for_visualizer = true);
    count: s64;
    bytes: s64;

    for summary: report.sorted_summaries {
        count += summary.count;
        bytes += summary.bytes;
    }

    // The two nonempty ranges and the page the pool committed for them.
    expected := 11 + cast(s64) Virtual_Memory.page_size();

    if count != 3 || bytes != expected {
        print("leak report has % ranges holding % bytes, want 3 holding %\n", count, bytes, expected);
        for summary: report.sorted_summaries print("  % x % bytes\n", summary.count, summary.bytes);
        assert(false);
    }

    D.deinit(*report);
}

#run,host exercise();

main :: () {
    exercise();
    print("ok\n");
}

// Cites: [@isomorphic-tech/jai-tree-sitter, tests/test.jai:23], [@aceinetx/jaixpr, main.jai:181]
//= stdout
//| ok
//= stderr
