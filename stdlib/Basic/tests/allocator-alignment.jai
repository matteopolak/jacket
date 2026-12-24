// test: timeout(60)
// Temporary storage and the pools hand out blocks aligned to 16 bytes, as the heap does. Optimized code assumes it for
// `float128` and other 16-byte values.
// Ours: found by review of the module.
#import "Basic";
#import "Pool";
F :: #import "Flat_Pool";

sum :: () -> float128 {
    a: [..] float128;
    a.allocator = temp;
    talloc(8);
    b: [..] float128;
    b.allocator = temp;

    for 1..4 array_add(*a, cast(float128) it);

    talloc(8);

    for 1..4 array_add(*b, cast(float128) it);

    total: float128;

    for i: 0..3 total += a[i] * b[i];

    return total;
}

aligned :: (memory: *void) -> bool {
    return cast(u64) memory % 16 == 0;
}

main :: () {
    assert(sum() == 30);

    for 1..5 assert(aligned(talloc(8 * it + 1)), "temporary storage");

    pool: Pool;

    defer release(*pool);

    for 1..5 assert(aligned(get(*pool, 8 * it + 1)), "Pool");

    // Flat_Pool reserves virtual memory, which wasm has none of.
    #if OS != .WASM {
        flat: F.Flat_Pool;

        defer F.fini(*flat);

        for 1..5 assert(aligned(F.get(*flat, 8 * it + 1)), "Flat_Pool");
    }

    print("ok\n");
}

//= stdout
//| ok
