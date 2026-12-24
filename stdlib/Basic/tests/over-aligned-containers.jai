#import "Basic";
#import "Hash_Table";
#import "Bucket_Array";
#import "Xar";
#import "Deep_Copy";
#import "Extensions/Hash_Map";
#import "Pool";

Wide :: struct #align 64 {
    x: s64;
}

// A pool set to the alignment holds the elements of every container at it.
main :: () {
    pool: Pool;

    defer release(*pool);

    set_allocators(*pool);
    pool.alignment = 64;
    push_allocator(.{ pool_allocator_proc, *pool });

    table: Table(s64, Wide);
    for 0..100 table_add(*table, it, .{ it });

    bucket: Bucket_Array(Wide, 8);
    for 0..20 bucket_array_add(*bucket, .{ it });

    xar: Xar(Wide, 4, 8);
    for 0..20 xar_add(*xar, .{ it });

    map: Map(s64, Wide);

    for 0..100 {
        insert(*map, it, .{ it });
    }

    values: [..] Wide;
    for 0..10 array_add(*values, .{ 10 - it });

    copy := array_copy(values);
    copied := Deep_Copy(*values, .{});

    assert(cast(u64) copied.data % 64 == 0 && cast(u64) copy.data % 64 == 0);
    print("ok\n");
}

// Ours: containers of an over-aligned type with a pool aligned as far
//= stdout
//| ok
//= stderr
