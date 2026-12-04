#import "Basic";

// A growable collection whose elements never move: `Bucket_Array(Type, items_per_bucket)`.
//
// Storage is a list of fixed-size buckets of `items_per_bucket` slots, allocated one at a time from the
// allocator in the `allocator` field (`context.allocator` when it is unset at the first add). Adding never
// moves existing elements, so a pointer to an element stays valid until that element is removed or the
// array is reset; this is what it is for. Removing leaves a hole that a later add fills, lowest free slot
// first, so there is no gap-free order. `count` is the number of live elements.
//
// Elements are addressed by the `Bucket_Locator` that `bucket_array_add` returns. The `for` loop visits live
// elements bucket by bucket, slot by slot, which is insertion order only until something has been removed.
// With `always_iterate_by_pointer` set, `it` is a pointer to the element even without `for *`.
//
// **Looping.** `for value: array` visits the live elements. A second name, as in `for value, index: array`, is the *index*:
// how many elements were visited before this one (`0`, `1`, `2`, ...), free slots skipped. It is not a `Bucket_Locator`
// and not a slot number, so do not hand it to `array[n]` or `bucket_array_find` once anything has been removed; keep the
// locator that `bucket_array_add` returned for that. To delete the element you are on, write `remove value;` (the name of
// the loop variable, `it` when you gave none) inside the loop. The loop carries on with the next element, and it needs no
// locator.
//
// ```jai
// array: Bucket_Array(int, 4);
// for 10..14 bucket_array_add(*array, it);
//
// for value, index: array {
//     assert(value == 10 + index); // counts the elements visited, removed ones too
//     if value == 11 || value == 13 remove value;
// }
//
// assert(array.count == 3);
// for value, index: array assert(value == 10 + 2 * index); // 10, 12, 14: numbered afresh
// bucket_array_reset(*array);
// ```
//
// `array[n]` is the element in the slot numbered `n` (`*array[n]` is its address), counted as
// `bucket * items_per_bucket + slot`; it fails an assert on a free slot, so after removals it is not the n-th live element.
//
// A `Bucket_Array` that is never reset leaks its buckets: call `bucket_array_reset` to free them.
//
// ```jai
// array: Bucket_Array(string, 4);
// locator, pointer := bucket_array_add(*array, "first");
// bucket_array_add(*array, "second");
//
// assert(bucket_array_find(*array, locator) == "first");
// assert(pointer.* == "first" && array.count == 2);
//
// bucket_array_remove(*array, locator);
// for name: array assert(name == "second");
// bucket_array_reset(*array);
// ```
// Sources: [@x-2026-01-25-2015487706839798040], [@jblow-stream-2019-01-29-game-engine-programming-animation-stuff, 1:56:20], [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:08:32]
Bucket_Array :: struct(type: Type, items_per_bucket: int, always_iterate_by_pointer := false) {
    count: s64;
    allocator: Allocator;
    My_Bucket :: Bucket(type, items_per_bucket);
    all_buckets: [..] *My_Bucket;
    unfull_buckets: [..] *My_Bucket;
    #assert items_per_bucket > 0;
}

// One bucket of a `Bucket_Array`: an occupancy flag and storage for each of `items_per_bucket` slots. Reachable through `all_buckets`; it is not meant to be created directly.
Bucket :: struct(type: Type, items_per_bucket: int) {
    occupied: [items_per_bucket] bool;
    data: [items_per_bucket] type = ---;
    lowest_maybe_not_occupied: s32;
    bucket_index: u32;
    count := 0;
}

// Where an element lives: the number of its bucket and its slot in that bucket.
//
// A locator stays valid, and keeps naming the same element, until that element is removed or the array is
// reset. Using a locator whose element was removed fails an assert for as long as the slot stays free
// (`bucket_array_find`, `bucket_array_find_pointer` and `bucket_array_remove` all check it). Once a later
// add reuses the slot the locator is not detected as stale: it then names the new occupant, so drop
// locators when you remove their elements.
// Sources: [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 1:12:10], [@gufnz/jaimodules-jai_parser, examples/experiment_allocation_eviction.jai:138], [@irvingwash/metal, source/asset_manager.jai:13]
Bucket_Locator :: struct {
    bucket_index: u32;
    slot_index: s32;
}

// Takes a free slot, allocating a new bucket when all are full. Returns a pointer to the slot and its locator.
//
// - initialize: set to `false` to leave the slot's bytes as they were.

// Claims a free slot and returns a pointer to it and its locator; the lower-level half of `bucket_array_add`.
//
// The element is set to the default value of the type, or left uninitialized with `$initialize` set to `false`, in which
// case the caller must write all of it.
//
// ```jai
// array: Bucket_Array(int, 4);
// slot, locator := find_and_occupy_empty_slot(*array);
// assert(slot.* == 0 && array.count == 1);
// slot.* = 9;
// assert(bucket_array_find(*array, locator) == 9);
// bucket_array_reset(*array);
// ```
// Sources: [@rluba/uniform, nfa.jai:172], [@davidcolson/photon, source/document.jai:405], [@dlandahl/theos-2, userspace/modules/Operating_System.jai:30]
find_and_occupy_empty_slot :: (using array: *Bucket_Array, $initialize := true) -> *array.type, Bucket_Locator {
    if !allocator.proc allocator = context.allocator;

    bucket: *array.My_Bucket;
    if unfull_buckets.count > 0 bucket = peek(unfull_buckets);
    else {
        bucket = cast(*array.My_Bucket) allocator.proc(.ALLOCATE, size_of(array.My_Bucket), 0, null, allocator.data);
        assert(bucket != null, "bucket allocation failed");
        memset(bucket, 0, size_of(array.My_Bucket));
        bucket.bucket_index = cast(u32) all_buckets.count;
        if !all_buckets.allocator.proc all_buckets.allocator = allocator;
        if !unfull_buckets.allocator.proc unfull_buckets.allocator = allocator;

        array_add(*all_buckets, bucket);
        array_add(*unfull_buckets, bucket);
    }

    index := bucket.lowest_maybe_not_occupied;
    while index < array.items_per_bucket && bucket.occupied[index] index += 1;

    assert(index < array.items_per_bucket);
    bucket.occupied[index] = true;
    bucket.count += 1;
    array.count += 1;
    bucket.lowest_maybe_not_occupied = index + 1;
    if bucket.count == array.items_per_bucket unfull_buckets.count -= 1;

    pointer := bucket.data.data + index;

    #if initialize Initialize(pointer);

    return pointer, Bucket_Locator.{ bucket.bucket_index, index };
}

// Puts `item` in a free slot and returns where it went and a pointer to it. The pointer stays valid as the array grows; use the locator to find or remove the item later.
//
// - item: copied into a free slot.

// Stores `item` in the first free slot and returns its `Bucket_Locator` and a pointer to the stored copy.
//
// A new bucket is allocated when all are full; its memory is zeroed and nothing else is moved. The pointer
// stays valid until the element is removed or the array reset.
//
// ```jai
// array: Bucket_Array(int, 2);
// a, pa := bucket_array_add(*array, 10);
// b, pb := bucket_array_add(*array, 20);
// c, pc := bucket_array_add(*array, 30); // starts a second bucket
// assert(array.count == 3 && c.bucket_index == 1);
//
// pa.* += 1; // pointers stay valid as the array grows
// assert(bucket_array_find(*array, a) == 11);
// bucket_array_reset(*array);
// ```
// Sources: [@gufnz/jaimodules-jai_parser, examples/experiment_allocation_eviction.jai:101], [@irvingwash/metal, source/asset_manager.jai:103], [@davidcolson/photon, source/project.jai:99]
bucket_array_add :: (using array: *Bucket_Array, item: array.type) -> Bucket_Locator, pointer: *array.type {
    pointer, locator := find_and_occupy_empty_slot(array, false);
    pointer.* = item;
    return locator, pointer;
} @ElementResult(0,0,1)

// A pointer to the element at `locator`, to change it in place. Fails an assert when the locator is out of range or names a free slot.
//
// ```jai
// array: Bucket_Array(int, 4);
// locator := bucket_array_add(*array, 1);
// bucket_array_find_pointer(*array, locator).* = 5;
// assert(bucket_array_find(*array, locator) == 5);
// bucket_array_reset(*array);
// ```
// Sources: [@irvingwash/metal, source/asset_manager.jai:86], [@davidcolson/photon, source/main.jai:384], [@dbechrd/jai-simpler, render.jai:88]
bucket_array_find_pointer :: (using array: *Bucket_Array, locator: Bucket_Locator) -> *array.type {
    assert(locator.bucket_index < all_buckets.count);
    bucket := all_buckets[locator.bucket_index];
    assert(locator.slot_index >= 0 && locator.slot_index < array.items_per_bucket && bucket.occupied[locator.slot_index]);
    return bucket.data.data + locator.slot_index;
} @BorrowsElement(0,1,0)

// Returns a pointer to element `index`, counting across all buckets.
//
// Fails an assert when `index` is negative or has no element.
operator *[] :: (using array: Bucket_Array, index: int) -> *array.type {
    assert(index >= 0);
    bucket_index := index / array.items_per_bucket;
    slot_index := index % array.items_per_bucket;

    assert(bucket_index < all_buckets.count);
    bucket := all_buckets[bucket_index];

    assert(bucket.occupied[slot_index]);

    return bucket.data.data + slot_index;
}

// The element at `locator`, by value. Fails an assert when the locator is out of range or names a free slot.
//
// ```jai
// array: Bucket_Array(string, 4);
// locator := bucket_array_add(*array, "hi");
// assert(bucket_array_find(*array, locator) == "hi");
// bucket_array_reset(*array);
// ```
// Sources: [@irvingwash/metal, source/asset_manager.jai:82], [@mintoya/open-jai, utils/stress.jai:3214]
bucket_array_find :: (using array: *Bucket_Array, locator: Bucket_Locator) -> array.type {
    return bucket_array_find_pointer(array, locator).*;
}

// Removes the element at `locator`, freeing its slot for a later add. Fails an assert when the locator names a free or invalid slot.
//
// The memory of the bucket is kept, and the element is not destroyed or cleared. No other element moves.
// To remove while looping, write `remove value;` in the `for` loop, with `value` the loop's variable (`it` by default),
// instead of calling this with a locator.
//
// ```jai
// array: Bucket_Array(int, 2);
// for 1..4 bucket_array_add(*array, it);
// for value: array {
//     if value % 2 == 0 remove value;
// }
// assert(array.count == 2);
// bucket_array_reset(*array);
// ```
// Sources: [@gufnz/jaimodules-jai_parser, examples/experiment_allocation_eviction.jai:104], [@irvingwash/metal, modules/Audio_Player/module.jai:52], [@davidcolson/photon, source/project.jai:82]
bucket_array_remove :: (using array: *Bucket_Array, locator: Bucket_Locator) {
    bucket_array_find_pointer(array, locator);
    bucket := all_buckets[locator.bucket_index];

    if bucket.count == array.items_per_bucket array_add(*unfull_buckets, bucket);

    bucket.occupied[locator.slot_index] = false;
    bucket.lowest_maybe_not_occupied = min(bucket.lowest_maybe_not_occupied, locator.slot_index);
    bucket.count -= 1;
    array.count -= 1;
} @RemovesElement(1)

// Frees every bucket through the array's allocator and empties the array, ready for reuse.
//
// Every pointer and locator into it becomes invalid. Elements are not destroyed first, so free what they own beforehand.
// Safe on an array that never held anything.
//
// ```jai
// array: Bucket_Array(int, 4);
// bucket_array_add(*array, 1);
// bucket_array_reset(*array);
// assert(array.count == 0);
// ```
// Sources: [@gufnz/jaimodules-jai_parser, examples/experiment_allocation_eviction.jai:109], [@ostef/ohmygui, module.jai:519], [@irvingwash/metal, source/asset_manager.jai:40]
bucket_array_reset :: (using array: *Bucket_Array) {
    for bucket: all_buckets allocator.proc(.FREE, 0, size_of(array.My_Bucket), bucket, allocator.data);
    array_reset(*all_buckets);
    array_reset(*unfull_buckets);
    count = 0;
}

// Lets a `Bucket_Array` be used in a `for` loop over its live elements, in bucket and slot order; `it_index` numbers the elements visited, `0`, `1`, `2`, ... with free slots skipped.
//
// `it_index`, the second name in `for value, index: array`, is a visit count, not a slot number and not a
// `Bucket_Locator`: after a removal it no longer matches what `array[n]` accepts. Keep the `Bucket_Locator` from
// `bucket_array_add` when you need to address an element.
//
// `for *` gives pointers, `for <` goes backwards, and `remove value;` (with `value` the loop's variable, `it` by default)
// deletes the current element, as `bucket_array_remove` would. Adding while iterating may or may not visit the new element.
//
// ```jai
// array: Bucket_Array(string, 2);
// for string.["a", "b", "c"] bucket_array_add(*array, it);
//
// for name, index: array {
//     if name == "b" remove name;
// }
// assert(array.count == 2);
// for name, index: array assert(name == ifx index == 0 then "a" else "c");
// bucket_array_reset(*array);
// ```
// Sources: [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 2:35:36], [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:11:17], [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:15:07]
for_expansion :: (array: *$T/Bucket_Array, body: Code, flags: For_Flags) #expand {
    #if (flags & .REVERSE) != 0 {
        index := array.count;
        b := array.all_buckets.count;

        while b > 0 {
            b -= 1;
            bucket := array.all_buckets[b];
            slot := array.items_per_bucket;

            while slot > 0 {
                slot -= 1;
                if !bucket.occupied[slot] continue;

                index -= 1;
                `it_index := index;

                #if (flags & .POINTER) != 0 || array.always_iterate_by_pointer {
                    `it := bucket.data.data + slot;
                    #insert (remove = {
                        bucket_array_remove(array, Bucket_Locator.{ bucket.bucket_index, cast(s32) slot });
                    }) body;
                } else {
                    `it := bucket.data[slot];
                    #insert (remove = {
                        bucket_array_remove(array, Bucket_Locator.{ bucket.bucket_index, cast(s32) slot });
                    }) body;
                }
            }
        }
    } else {
        index: int;

        for bucket: array.all_buckets for slot : 0..array.items_per_bucket - 1 {
            if !bucket.occupied[slot] continue;

            `it_index := index;
            defer index += 1;

            #if (flags & .POINTER) != 0 || array.always_iterate_by_pointer {
                `it := bucket.data.data + slot;
                #insert (remove = {
                    bucket_array_remove(array, Bucket_Locator.{ bucket.bucket_index, cast(s32) slot });
                }) body;
            } else {
                `it := bucket.data[slot];
                #insert (remove = {
                    bucket_array_remove(array, Bucket_Locator.{ bucket.bucket_index, cast(s32) slot });
                }) body;
            }
        }
    }
}
