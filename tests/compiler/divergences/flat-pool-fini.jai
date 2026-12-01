// fini gives a Flat_Pool's memory back and leaves it empty, holding no pointer into what it released;
// a get afterwards starts a new reservation.

#import "Basic";
#import "Flat_Pool";

main :: () {
    pool: Flat_Pool;
    p := cast(*u8) get(*pool, 64);
    p[0] = 1;
    fini(*pool);
    print("after fini: memory_base=% current_point=% (want null null)\n", pool.memory_base, pool.current_point);
    assert(pool.memory_base == null && pool.current_point == null);
    q := cast(*u8) get(*pool, 64);
    q[63] = 2;
    print("get after fini gives null: % (want false)\n", q == null);
    assert(q != null);
    fini(*pool);
    print("ok\n");
}
