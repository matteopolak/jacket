// A view converts implicitly to a resizable array: the array borrows the view's storage, grows into
// storage of its own, and never frees what it borrowed.
#import "Basic";

Options :: struct {
    paths: [..] string;
}

Counting :: struct {
    allocations: int;
    frees: int;
    freed_borrowed: bool;
    borrowed: *void;
}

counting := Counting.{};

counting_allocator :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory_pointer: *void, proc_data: *void) -> *void {
    if mode == .ALLOCATE || mode == .RESIZE counting.allocations += 1;

    if mode == .FREE {
        counting.frees += 1;
        if old_memory_pointer == counting.borrowed counting.freed_borrowed = true;
    }

    return context.default_allocator.proc(mode, size, old_size, old_memory_pointer, proc_data);
}

fixed_paths :: () -> [] string {
    return string.["one", "two", "three"];
}

total :: (values: [..] int) -> int {
    sum := 0;
    for values sum += it;
    return sum;
}

// Overloads for a view and for a resizable array each keep taking their own type.
which :: (values: [] int) -> int {
    return 1;
}

which :: (values: [..] int) -> int {
    return 2;
}

// With only a resizable parameter, a view converts.
only_resizable :: (values: [..] int) -> int {
    return values.count;
}

// The other conversions still win over the borrow.
boxed :: (value: Any) -> int {
    return 10;
}

boxed :: (values: [..] int) -> int {
    return 20;
}

main :: () {
    // Assigning a view to a field.
    options: Options;
    options.paths = fixed_paths();
    assert(options.paths.count == 3);
    assert(options.paths.allocated == 0);
    assert(options.paths[0] == "one" && options.paths[2] == "three");

    // Initialization of a variable and of a struct literal field.
    view: [] string = fixed_paths();
    copy: [..] string = view;

    assert(copy.data == view.data && copy.count == 3 && copy.allocated == 0);

    literal := Options.{ paths = view };

    assert(literal.paths.data == view.data);

    // The first growth copies into new storage; the original is untouched.
    array_add(*options.paths, "four");
    assert(options.paths.count == 4);
    assert(options.paths.data != view.data);
    assert(options.paths.allocated >= 4);
    assert(options.paths[0] == "one" && options.paths[3] == "four");
    assert(view.count == 3 && view[0] == "one" && view[1] == "two" && view[2] == "three");
    array_free(options.paths);

    // A borrowed array longer than the first capacity keeps all of its elements when it grows.
    numbers: [] int = int.[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    long: [..] int = numbers;

    array_add(*long, 13);
    assert(long.count == 13 && total(long) == 91 && long[12] == 13);
    assert(numbers[11] == 12 && numbers.count == 12);
    array_reserve(*long, 100);
    assert(long.allocated >= 100 && total(long) == 91);
    array_free(long);

    // Reserving or resizing a borrowed array copies it too.
    resized: [..] int = numbers;

    array_resize(*resized, 14);
    assert(resized.count == 14 && resized[11] == 12 && resized[13] == 0);
    array_free(resized);

    // Freeing or resetting a borrowed array does not free the borrowed memory.
    heap: [] int;

    array_resize(*heap, 4);
    counting = .{};
    counting.borrowed = heap.data;

    {
        push_allocator(.{ counting_allocator, null });
        borrowed: [..] int = heap;

        array_free(borrowed);
        array_reset(*borrowed);
        assert(borrowed.count == 0 && borrowed.data == null);

        // Growing it frees nothing either: the borrowed block is not ours to give back.
        again: [..] int = heap;

        array_add(*again, 5);
        assert(counting.allocations == 1 && counting.frees == 0);
        array_free(again);
        assert(counting.frees == 1 && !counting.freed_borrowed);
    }

    assert(heap.count == 4);
    array_free(heap);

    // Overload choice: an exact match wins, the borrow is the last resort.
    view_ints: [] int = numbers;
    resizable_ints: [..] int;

    assert(which(view_ints) == 1);
    assert(which(resizable_ints) == 2);
    assert(which(numbers) == 1 && which(int.[1, 2]) == 1);
    assert(only_resizable(view_ints) == 12);
    assert(boxed(view_ints) == 10);
    assert(boxed(resizable_ints) == 20);

    // An empty view is an empty array.
    nothing: [] int;
    empty: [..] int = nothing;

    assert(empty.count == 0 && empty.data == null);
    array_add(*empty, 1);
    assert(empty.count == 1 && empty[0] == 1);
    array_free(empty);

    print("ok\n");
}
// Cites: [@tsoding-daily-2021-05-23-when-ui-library-bad-offline-stream, 0:15:26], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 2:12:30]
