// Checks the rules of docs/spec/types/arrays.md.
#import "Basic";
#import "Bucket_Array";

Splash :: struct {
    strength := 3;
    angle: float32 = 1.5;
}

Wrapper :: struct {
    items: [4] int;
}

// An element of a constant array is a constant, so it can size another array.
SIZES :: int.[1, 4, 9];

Table :: struct {
    cells: [SIZES[2]] u8;
}

// A global array of structs has its initialisers applied before main.
global_splashes: [3] Splash;

// A `[..]` parameter behind a pointer, with null as the default.
dragon_segments :: (segments: *[..] int = null) -> int {
    if !segments return -1;
    return segments.count;
}

// An array passed to a procedure is a view onto the caller's data; a view parameter takes any array.
sum_view :: (values: [] int) -> int {
    total := 0;
    for values total += it;
    return total;
}

// Arrays provide an overload of `[]`.
Ring :: struct {
    cells: [4] int;
}

operator [] :: (ring: Ring, index: int) -> int {
    return ring.cells[index % 4];
}

// `#no_abc` turns the bounds check off for a procedure.
read_past :: (view: [] int) -> int #no_abc {
    return view[view.count];
}

// `#no_abc` may also prefix any expression: a returned value, an assigned value or an argument.
read_past_in_return :: (view: [] int) -> int {
    return #no_abc view[view.count];
}

// Value semantics: a fixed-size parameter gets a copy and a view parameter shares the caller's elements.
read_fixed :: (values: [3] int) -> int {
    return values[0] + values[2];
}

write_view :: (values: [] int) {
    values[0] = 9;
}

identity :: (x: int) -> int {
    return x;
}

CountingState :: struct {
    allocations: int;
}

counting_allocator :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode == .ALLOCATE || mode == .RESIZE {
        (cast(*CountingState) data).allocations += 1;
    }

    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

main :: () {
    // An array is a `while` condition while it holds elements.
    pending: [..] int;

    array_add(*pending, 1, 2);
    drained := 0;

    while pending {
        pop(*pending);
        drained += 1;
    }

    assert(drained == 2);
    array_free(pending);

    // Fixed-size arrays: the length is in the type and is known without storing a count.
    splashes: [8] Splash;

    assert(splashes.count == 8 && size_of(type_of(splashes)) == 8 * size_of(Splash));
    assert(splashes[5].strength == 3 && splashes[7].angle == 1.5);

    // Type identity: fixed-size arrays are one type only when their lengths and elements match.
    assert([3] int == [3] int && [3] int != [4] int && [3] int != [3] s8);
    assert(type_of(splashes) == [8] Splash);

    // A multidimensional array occupies a single block of memory.
    grid: [3][4] int;

    assert(size_of(type_of(grid)) == 3 * 4 * size_of(int));
    grid[2][3] = 5;
    assert(*grid[2][3] == cast(*int) *grid[0] + 11);

    // The count of an array is an s64; a nonempty array is true as a condition and an empty one is false.
    assert(type_of(splashes.count) == s64);
    empty: [] int;
    one := int.[7];
    dynamic: [..] int;

    if empty assert(false);
    if !one assert(false);

    assert(!dynamic && !empty && !!one);
    array_add(*dynamic, 1);
    assert(!!dynamic);

    // `[..]` is a dynamic array and `[]` is an array whose size is unknown (a view).
    #assert size_of([] int) == 16;
    #assert size_of([..] int) == 16 + 16 + 8;
    assert(dragon_segments() == -1 && dragon_segments(*dynamic) == 1);

    // Dynamic arrays store their data, count, capacity and allocator.
    for 1..9 array_add(*dynamic, it);

    assert(dynamic.count == 10 && dynamic.allocated >= 10 && dynamic.data != null);
    assert(dynamic.allocator.proc == context.allocator.proc);

    // The allocator is taken from the context on creation and kept for later operations.
    state: CountingState;
    counted: [..] int;

    {
        push_context {
            context.allocator = Allocator.{ counting_allocator, *state };
            array_add(*counted, 1);
        }
    }

    first := state.allocations;

    assert(first > 0);
    for 1..64 array_add(*counted, it);

    assert(state.allocations > first && counted.count == 65);
    array_free(counted);

    // Adding can reallocate, so element pointers are not stable.
    growing: [..] int;

    array_add(*growing, 1);
    before := growing.data;

    for 1..1000 array_add(*growing, it);

    assert(growing.data != before || growing.allocated > 1);

    // A view over an array literal.
    numbers: [] int = .[1, 3, 5, 7, 9];

    assert(numbers.count == 5 && numbers[4] == 9);

    // A resizable array and a fixed array both convert to a view.
    assert(sum_view(numbers) == 25 && sum_view(dynamic) == 46 && sum_view(one) == 7);

    // Subscripting: the result is the element type, and `[]` can be overloaded.
    assert(type_of(splashes[0]) == Splash && type_of(numbers[0]) == int);
    ring: Ring;
    ring.cells = .[10, 11, 12, 13];
    assert(ring[5] == 11 && ring[3] == 13);

    // A constant index into a constant array is its element, usable as a size.
    table: Table;
    sized: [SIZES[1]] int;
    sum_sizes: [SIZES[0] + SIZES[1]] s16;

    assert(table.cells.count == 9 && sized.count == 4 && sum_sizes.count == 5);

    // Value semantics: assignment copies the elements and so does a struct holding an array.
    original := int.[1, 2, 3];
    copy := original;
    copy[0] = 99;
    assert(original[0] == 1 && copy[0] == 99);
    wrapped := Wrapper.{ .[1, 2, 3, 4] };
    wrapped_copy := wrapped;
    wrapped_copy.items[3] = 0;
    assert(wrapped.items[3] == 4);

    // A fixed-size array goes to a fixed-size parameter as a copy and to a view parameter as a view.
    shared := int.[1, 2, 3];

    assert(read_fixed(shared) == 4);
    write_view(shared);
    assert(shared[0] == 9 && read_fixed(shared) == 12);

    // Subscripting a pointer to an element counts elements from the pointer.
    word := "abc";

    assert(word.data[1] == #char "b" && type_of(word.data[0]) == u8);

    // Elements of a global array are initialised before main.
    assert(global_splashes[2].strength == 3 && global_splashes[0].angle == 1.5);

    // Bucket arrays: pointers stay valid as the array grows, and slots fill from the first non-full bucket.
    buckets: Bucket_Array(int, 2);
    a, pa := bucket_array_add(*buckets, 10);
    b, pb := bucket_array_add(*buckets, 20);
    c, pc := bucket_array_add(*buckets, 30);

    for 1..40 bucket_array_add(*buckets, it);

    assert(buckets.count == 43 && a.bucket_index == 0 && c.bucket_index == 1);
    assert(pa.* == 10 && pb.* == 20 && pc.* == 30 && bucket_array_find_pointer(*buckets, a) == pa);
    bucket_array_remove(*buckets, a);
    reused, pd := bucket_array_add(*buckets, 77);

    assert(reused.bucket_index == a.bucket_index && reused.slot_index == a.slot_index && pd == pa);
    bucket_array_reset(*buckets);

    // Bounds checking: `#no_abc` on a procedure, a loop, an `if` or a block turns the check off.
    backing := int.[1, 2, 3, 4];
    view: [] int = backing;
    view.count = 2;
    assert(read_past(view) == 3);
    assert(read_past_in_return(view) == 3);
    assigned := #no_abc view[view.count];

    assert(assigned == 3 && identity(#no_abc view[view.count]) == 3);
    sum := 0;
    for 0..2 #no_abc sum += view[it];

    assert(sum == 6);

    #no_abc {
        assert(view[2] == 3);
    }

    index := 2;
    while index < 4 #no_abc {
        sum += view[index];
        index += 1;
    }

    assert(sum == 13);
    if view.count == 2 #no_abc then sum = view[3];

    assert(sum == 4);

    #if false {
        // not yet: an index that is statically known to be out of range is a compile-time error
        // (today the bounds check fails when the program runs).
        constant_out: [4] int;
        constant_out[4] = 1;
        literal_out := int.[1, 2, 3][3];
    }

    // Array operations that need the count stay in range.
    values: [..] int;

    array_add(*values, 1, 3);
    array_insert_at(*values, 2, 1);
    assert(values.count == 3 && values[1] == 2 && values[2] == 3);
    assert(pop(*values) == 3);
    array_unordered_remove_by_index(*values, 1);
    assert(values.count == 1 && values[0] == 1);
}
