#import "Basic";

// `Xar(Element_Type, first_chunk_size_shift, max_chunks)` stores its elements in separately allocated chunks.
//
// The first two chunks hold `1 << first_chunk_size_shift` elements and each later chunk doubles, so the three parameters fix the capacity; adding past it fails an assert. Chunks come from `allocator` (`context.allocator` when unset) as they are needed, and `xar_reset` frees them.
//
// ```jai
// array: Xar(string, 3, 4); // chunks of 8, 8, 16, 32
// xar_add(*array, "a");
// xar_add(*array, "b");
// assert(array.count == 2);
// xar_reset(*array);
// ```
// Sources: [@tackwin/iceescape, src/Store.jai:53], [@fda0/treasure, src/modules/tr_box_layout.jai:1743]
Xar :: struct(Element_Type: Type, first_chunk_size_shift: u8, max_chunks: int) {
    count: s64;
    chunks: [max_chunks] *Element_Type;
    allocator: Allocator;
    #assert max_chunks > 0 && cast(s64) first_chunk_size_shift + max_chunks - 1 < 63;
}

// Appends `el` and returns a pointer to the stored copy, or `null` if a chunk could not be allocated.
//
// ```jai
// array: Xar(int, 2, 4);
// slot := xar_add(*array, 7);
// slot.* += 1;
// assert(slot.* == 8);
// xar_reset(*array);
// ```
// Sources: [@tackwin/iceescape, src/Instance.jai:322], [@fda0/treasure, src/modules/tr_box_layout.jai:670]
xar_add :: (array: *Xar, el: array.Element_Type) -> *array.Element_Type {
    chunk, offset, cap := location(array.*, array.count);
    if !array.chunks[chunk] {
        if !array.allocator.proc array.allocator = context.allocator;

        #if size_of(array.Element_Type) > 0 assert(cap <= 0x7fffffffffffffff / size_of(array.Element_Type));
        memory := array.allocator.proc(.ALLOCATE, cap * size_of(array.Element_Type), 0, null, array.allocator.data);
        if !memory return null;

        check_element_alignment(memory);
        array.chunks[chunk] = cast(*array.Element_Type) memory;
    }

    result := array.chunks[chunk] + offset;
    result.* = el;
    array.count += 1;

    return result;
}

// Frees every chunk and empties the array, so it can be used again. Pointers into it are invalid afterwards. The elements are not destroyed first.
//
// ```jai
// array: Xar(int, 2, 4);
// xar_add(*array, 1);
// xar_reset(*array);
// assert(array.count == 0);
// ```
// Sources: [@tackwin/iceescape, src/Instance.jai:193]
xar_reset :: (array: *Xar) {
    cap := (cast(s64) 1) << array.first_chunk_size_shift;

    for i: 0..array.max_chunks - 1 {
        if array.chunks[i] array.allocator.proc(.FREE, 0, cap * size_of(array.Element_Type), array.chunks[i], array.allocator.data);
        array.chunks[i] = null;
        if i > 0 cap *= 2;
    }

    array.count = 0;
}

// Makes a `Xar` work in a `for` loop: `it` is the element (a pointer with `for *`) and `it_index` its index. Do not add during the loop. Reverse loops are a compile error.
//
// ```jai
// array: Xar(int, 2, 4);
// for 1..3 xar_add(*array, it);
// total := 0;
// for array total += it * it_index;
// assert(total == 8);
// xar_reset(*array);
// ```
// Sources: [@jblow-stream-2020-06-22-programming-compiler-stuff, 2:37:44]
for_expansion :: (array: *$T/Xar, body: Code, flags: For_Flags) #expand {
    #assert (flags & .REVERSE) == 0, "reverse Xar iteration is unsupported";

    for index: 0..array.count - 1 {
        pointer := element_pointer(array.*, index);

        `it_index := index;

        #if (flags & .POINTER) != 0 {
            `it := pointer;
            #insert body;
        } else {
            `it := pointer.*;
            #insert body;
        }
    }
}

// Sorts in place with a three-way comparator (negative, zero or positive). Despite the name it is an unstable heap sort, `O(n log n)`; it returns nothing and has no key form.
//
// ```jai
// array: Xar(int, 2, 4);
// for value: int.[3, 1, 2] xar_add(*array, value);
// quick_sort(array, (a: int, b: int) -> int {
//     return a - b;
// });
// first := true;
// for array if first {
//     assert(it == 1);
//     first = false;
// }
// xar_reset(*array);
// ```
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:42:31], [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 2:39:55], [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 2:12:37]
quick_sort :: (array: $T/Xar, f: (T.Element_Type, T.Element_Type) -> $R) {
    sort_in_place(array, f);
}

#scope_file

location :: (array: $T/Xar, index: int) -> (chunk: int, offset: int, cap: int) {
    assert(index >= 0);
    cap := (cast(s64) 1) << array.first_chunk_size_shift;
    chunk: s64;
    offset := index;

    while offset >= cap {
        offset -= cap;
        if chunk > 0 cap *= 2;
        chunk += 1;
        assert(chunk < array.max_chunks, "Xar configured capacity exceeded");
    }

    return chunk, offset, cap;
}

element_pointer :: (array: $T/Xar, index: int) -> *array.Element_Type {
    chunk, offset := location(array, index);
    assert(array.chunks[chunk] != null);
    return array.chunks[chunk] + offset;
}

sort_in_place :: (array: $T/Xar, f: (T.Element_Type, T.Element_Type) -> $R) {
    root := array.count / 2;
    while root > 0 {
        root -= 1;
        sift(array, root, array.count, f);
    }

    end := array.count;
    while end > 1 {
        end -= 1;
        swap(element_pointer(array, 0), element_pointer(array, end));
        sift(array, 0, end, f);
    }
}

sift :: (array: $T/Xar, root: s64, count: s64, f: (T.Element_Type, T.Element_Type) -> $R) {
    index := root;
    while index * 2 + 1 < count {
        child := index * 2 + 1;
        if child + 1 < count && f(element_pointer(array, child).*, element_pointer(array, child + 1).*) < 0 child += 1;
        if f(element_pointer(array, index).*, element_pointer(array, child).*) >= 0 break;

        swap(element_pointer(array, index), element_pointer(array, child));
        index = child;
    }
}

#import "internal/allocation/element-alignment";
