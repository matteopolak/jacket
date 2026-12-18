// Reading what a client holds, for game code, the editor and tests.

// The replicated entity a client holds for server net id `id`, or null.
net_remote :: (net: *Net, id: u32) -> *Client_Entity {
    if id == 0 return null;

    slot := cast(s64) id_slot(id);
    if slot >= net.remote.count return null;

    ce := *net.remote[slot];
    if ce.id != id return null;

    return ce;
}

// Sample `age` places back from the newest.
net_sample :: (ce: *Client_Entity, age: s32) -> Interp_Sample {
    index := ce.sample_next - 1 - age;
    while index < 0 index += 8;
    return ce.samples[index];
}
