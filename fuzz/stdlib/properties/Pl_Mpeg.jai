// pl_mpeg is C: the buffer takes a capacity it can allocate, and doubles it to make room, so never 0.

// What is written to a buffer of either kind is all taken.
fuzz_pl_mpeg_buffer :: (r: *Rng) {
    capacity := cast(u64) (1 + below(r, 1 << 16));
    buffer := ifx chance(r, 2) then Target.plm_buffer_create_with_capacity(capacity) else Target.plm_buffer_create_for_appending(capacity);

    defer Target.plm_buffer_destroy(buffer);

    for 0..below(r, 4) {
        data := gen(r, string);
        written := Target.plm_buffer_write(buffer, data.data, cast(u64) data.count);

        assert(written == cast(u64) data.count, "the buffer grows to take what is written");
    }
}
