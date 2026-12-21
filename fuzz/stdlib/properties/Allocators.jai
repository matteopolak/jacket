// Random operation sequences on the object and handle pools, checked against a plain model of what should be live. The
// checks are the ones `stdlib/Extensions/Allocators/tests/models.jai` runs as property tests.
#load "../../../stdlib/Extensions/Allocators/tests/models.jai";

fuzz_object_pool_model :: (r: *Rng) {
    model_object_pool(gen(r, string));
}

fuzz_handle_pool_model :: (r: *Rng) {
    model_handle_pool(gen(r, string));
}
