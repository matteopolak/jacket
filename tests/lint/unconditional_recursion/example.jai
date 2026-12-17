#import "Basic";

Pool :: struct {
    slots: [..] int;
}

free :: (pool: *Pool) {
    array_free(pool.slots);
    free(pool);
}

main :: () {
    pool := New(Pool);
    free(pool);
}
