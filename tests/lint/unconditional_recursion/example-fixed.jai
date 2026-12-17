#import "Basic";

Pool :: struct {
    slots: [..] int;
}

free :: (pool: *Pool) {
    array_free(pool.slots);
    free(cast(*void) pool);
}

main :: () {
    pool := New(Pool);
    free(pool);
}
