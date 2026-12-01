// A Pool request that can't be met returns null and leaves the pool usable.

#import "Basic";
#import "Pool";

main :: () {
    pool: Pool;
    p := get(*pool, 0x7fff_ffff_ffff_fff0); // adding the block header to this size overflows s64

    print("get(huge) = %\n", p);
    assert(p == null);
    q := get(*pool, 64); // the pool still works

    print("get(64) afterwards = %\n", q);
    assert(q != null);
    release(*pool);
    print("ok\n");
}
