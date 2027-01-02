// A note with problems leaves nothing allocated in `context.allocator` beyond what its `Reading`
// holds: the problems, `given`, and the strings and lists of the value.
#import "Basic";
#import "String";
Reflect :: #import "Extensions/Reflect";

Point :: struct {
    x: s32; @Positional
    y: s32; @Positional
}

Box :: struct {
    label: string;
    at: Point;
    sizes: [] s32;
}

live: s64;

counting :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    base := context.default_allocator;

    if mode == .ALLOCATE || (mode == .RESIZE && !old_memory) live += 1;
    if mode == .FREE && old_memory live -= 1;

    return base.proc(mode, size, old_size, old_memory, base.data);
}

// Reads `note`, frees what the reading owns and returns how many allocations are left over.
// `owned_label` says the label was decoded, so it is the reading's own.
left_after :: (note: string, owned_label := false) -> s64 {
    before := live;
    reading := Reflect.read_note(.[note], Box);

    for reading.problems free(it.message);

    array_free(reading.problems);
    array_free(reading.given);
    array_free(reading.value.sizes);
    if owned_label free(reading.value.label);

    return live - before;
}

check :: (note: string, owned_label := false, loc := #caller_location) {
    left := left_after(note, owned_label);

    assert(left == 0, "line %: % allocations left by `%`", loc.line_number, left, slice(note, 0, min(note.count, 60)));
}

main :: () {
    // Longer than a string builder holds in itself, so decoding it allocates.
    long := join(..repeated("abcdefgh", 2000), "");

    context.allocator = .{ counting, null };

    check("Box(at(1, 2, nope=3))");
    check("Box(at(1, 2), sizes(1, x, 3), nope=1)");
    check("Box(at(x=q), at(1))");
    check("Box(sizes(1), sizes(2))");
    check("Box(label=");
    check(tprint("Box(label=\"\\t%\")", long), owned_label = true);
    check(tprint("Box(label=\"%\\q\")", long));
}

repeated :: (text: string, count: int) -> [] string {
    parts := NewArray(count, string,, temp);

    for *parts it.* = text;

    return parts;
}

//= exit 0
