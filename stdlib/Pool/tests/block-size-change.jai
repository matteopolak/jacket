// Ours: a kept block smaller than `memblock_size` is not handed out as a full one after the size is raised.
#import "Basic";
#import "Pool";

main :: () {
    pool: Pool;

    pool.memblock_size = 1024;
    get(*pool, 16);
    reset(*pool);

    pool.memblock_size = 65536;
    guard := cast(*u8) alloc(4000);

    memset(guard, 7, 4000);
    big := cast(*u8) get(*pool, 6000);

    memset(big, 0xee, 6000);
    assert(pool_allocator_proc(.IS_THIS_YOURS, 0, 0, big + 5999, *pool) != null);
    for 0..3999 assert(guard[it] == 7);

    // Raising the size with a block in use leaves that block's bytes as the only ones `reset` fills.
    release(*pool);
    pool.overwrite_memory = true;
    pool.memblock_size = 1024;
    small := cast(*u8) get(*pool, 16);

    pool.memblock_size = 65536;
    assert(pool_allocator_proc(.IS_THIS_YOURS, 0, 0, small + 2000, *pool) == null);
    reset(*pool);
    for 0..3999 assert(guard[it] == 7);

    release(*pool);
    free(guard);
    print("ok\n");
}

//= stdout
//| ok
