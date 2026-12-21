// Random operation sequences on the object pool, the handle pool and the offset allocator, checked against a plain model
// of what should be live. The checks are the ones `stdlib/Extensions/Allocators/tests/models.jai` runs as property tests.
#load "../../../stdlib/Extensions/Allocators/tests/models.jai";

fuzz_object_pool_model :: (r: *Rng) {
    model_object_pool(gen(r, string));
}

fuzz_handle_pool_model :: (r: *Rng) {
    model_handle_pool(gen(r, string));
}

fuzz_offset_allocator_model :: (r: *Rng) {
    model_offset_allocator(gen(r, string));
}
