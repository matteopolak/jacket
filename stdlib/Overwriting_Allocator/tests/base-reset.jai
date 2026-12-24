// Ours: the wrapper outlives a reset of the pool or temporary storage it wraps.
#import "Basic";
#import "Overwriting_Allocator";
#import "Pool";

check :: (allocator: Allocator, reset_base: Code) #expand {
    before := alloc(8,, allocator);

    #insert reset_base;

    // The same address comes back with another size.
    after := cast(*u8) alloc(64,, allocator);

    assert(after == before);
    after = realloc(after, 128, 64, allocator);
    assert(after[0] == 0xcd);
    free(after, allocator);
}

main :: () {
    pool: Pool;

    set_allocators(*pool);
    defer release(*pool);

    over_pool := get_overwriting_allocator(.{ pool_allocator_proc, *pool });

    check(over_pool, #code reset(*pool));

    over_temp := get_overwriting_allocator(temp);
    mark := get_temporary_storage_mark();

    check(over_temp, #code set_temporary_storage_mark(mark));
    print("ok\n");
}

//= stdout
//| ok
