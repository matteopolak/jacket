#import "Basic";
using X :: #import "Xar";

Probe :: struct {
    base: Allocator;
    allocations: s64;
    frees: s64;
    bytes: s64;
}

forward :: (mode: Allocator_Mode, size: s64, old_size: s64, memory: *void, data: *void) -> *void {
    probe := cast(*Probe) data;

    if mode == .ALLOCATE {
        probe.allocations += 1;
        probe.bytes += size;
    }

    if mode == .FREE {
        probe.frees += 1;
        probe.bytes -= old_size;
    }

    return probe.base.proc(mode, size, old_size, memory, probe.base.data);
}

compare :: (a: s64, b: s64) -> s32 {
    if a < b return -1;
    if a > b return 1;
    return 0;
}

main :: () {
    probe: Probe;
    probe.base = context.allocator;
    array: X.Xar(s64, 2, 6);
    array.allocator = .{ forward, *probe };
    first := X.xar_add(*array, cast(s64) 99);

    for i: 1..99 assert(X.xar_add(*array, 99 - i) != null);

    assert(array.count == 100 && probe.allocations == 6);
    assert(array.chunks[0] != null && array.chunks[5] != null);
    assert(first == array.chunks[0] && first.* == 99);
    for *array it.* += 1;

    assert(first.* == 100);
    for array assert(it == 100 - it_index);

    X.quick_sort(array, compare);
    for array assert(it == it_index + 1);

    X.quick_sort(array, (a, b) => compare(b, a));
    for array assert(it == 100 - it_index);

    saved := array.allocator;

    X.xar_reset(*array);
    assert(array.count == 0 && probe.allocations == probe.frees && probe.bytes == 0 && array.allocator.proc == saved.proc);
    for chunk: array.chunks assert(chunk == null);

    captured: X.Xar(s32, 1, 4);

    {
        push_allocator(Allocator.{ forward, *probe });
        assert(X.xar_add(*captured, cast(s32) 0) != null);
    }

    for i: 1..7 assert(X.xar_add(*captured, cast(s32) i) != null);

    assert(captured.allocator.proc == forward);
    X.xar_reset(*captured);
    assert(probe.allocations == probe.frees && probe.bytes == 0);
    print("ok\n");
}

// Cites: [@fda0/treasure, src/modules/tr_box_layout.jai:670], [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 1:53:53], [@tackwin/iceescape, src/Instance.jai:193]
//= stdout
//| ok
