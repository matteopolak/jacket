// Saving, loading and hashing the simulation state, for rollback networking and tests.

STATE_MAGIC :: 0x50485953; // "PHYS"
STATE_VERSION :: 1;

// Appends `bytes` raw bytes at `src` to `out`.
write_bytes :: (out: *[..] u8, src: *void, bytes: int) {
    if bytes <= 0 return;
    start := out.count;
    array_resize(out, start + bytes);
    memcpy(out.data + start, src, bytes);
}

// Appends one plain value.
write_value :: (out: *[..] u8, value: $T) {
    v := value;
    write_bytes(out, *v, size_of(T));
}

// Appends an array of plain values: its count, then its items.
write_array :: (out: *[..] u8, a: [] $T) {
    write_value(out, cast(s64) a.count);
    write_bytes(out, a.data, a.count * size_of(T));
}

// A cursor over saved bytes.
State_Reader :: struct {
    data: [] u8;
    at: int;
    ok: bool = true;
}

// Reads one plain value.
read_value :: (r: *State_Reader, $T: Type) -> T {
    v: T;

    if r.at + size_of(T) > r.data.count {
        r.ok = false;
        return v;
    }

    memcpy(*v, r.data.data + r.at, size_of(T));
    r.at += size_of(T);

    return v;
}

// Reads an array saved with `write_array` into `a`, replacing its contents.
read_array :: (r: *State_Reader, a: *[..] $T) {
    n := read_value(r, s64);
    bytes := n * size_of(T);

    if !r.ok || n < 0 || r.at + bytes > r.data.count {
        r.ok = false;
        return;
    }

    array_resize(a, n);
    if bytes > 0 memcpy(a.data, r.data.data + r.at, bytes);

    r.at += bytes;
}

// Writes everything that changes while the world runs into `out` (cleared first): bodies, joints,
// contacts with their warm-start impulses, and the clock. Shapes and settings are not saved: the
// world must be loaded with the same shapes it was saved with.
//
// ```jai
// bytes: [..] u8;
// save_state(world, *bytes);
// step(world, 1.0 / 60);
// assert(load_state(world, bytes));
// ```
save_state :: (world: *Physics_World, out: *[..] u8) {
    out.count = 0;
    write_value(out, cast(u32) STATE_MAGIC);
    write_value(out, cast(u32) STATE_VERSION);
    write_value(out, world.accumulator);
    write_value(out, world.step_count);
    write_value(out, cast(s64) world.shapes.count);

    s := *world.bodies;

    #insert -> string {
        sb: String_Builder;
        for m: type_info(Body_Store).members print_to_builder(*sb, "    write_array(out, s.%);\n", m.name);
        return builder_to_string(*sb);
    }

    write_array(out, world.slot_generation);
    write_array(out, world.slot_dense);
    write_array(out, world.free_slots);
    write_array(out, world.joints);
    write_array(out, world.joint_generation);
    write_array(out, world.joint_dense);
    write_array(out, world.joint_free);
    write_array(out, world.manifolds);
}

// Restores a state written by `save_state`. Returns false, leaving the world unusable until the next
// good load, if the bytes are damaged or were saved with a different set of shapes.
load_state :: (world: *Physics_World, bytes: [] u8) -> bool {
    r := State_Reader.{ data = bytes };

    if read_value(*r, u32) != STATE_MAGIC || read_value(*r, u32) != STATE_VERSION return false;

    world.accumulator = read_value(*r, float);
    world.step_count = read_value(*r, u64);
    if read_value(*r, s64) > world.shapes.count return false; // shapes are only ever added

    s := *world.bodies;

    #insert -> string {
        sb: String_Builder;
        for m: type_info(Body_Store).members print_to_builder(*sb, "    read_array(*r, *s.%);\n", m.name);
        return builder_to_string(*sb);
    }

    read_array(*r, *world.slot_generation);
    read_array(*r, *world.slot_dense);
    read_array(*r, *world.free_slots);
    read_array(*r, *world.joints);
    read_array(*r, *world.joint_generation);
    read_array(*r, *world.joint_dense);
    read_array(*r, *world.joint_free);
    read_array(*r, *world.manifolds);
    if !r.ok return false;

    for sh: s.shape if sh.index == 0 || sh.index > cast(u32) world.shapes.count return false;

    // The tree is rebuilt from the saved fat boxes; its layout never affects results.
    items := NewArray(s.id.count, Bvh_Item(3, float32, s32),, temp);
    for *items it.* = .{ cast(s32) s.id[it_index].index, s.fat[it_index] };

    build(*world.tree, items, allocator = tree_allocator(world));

    rebuild_joint_pairs(world);

    world.events.count = 0;
    world.merged_manifolds.count = 0;
    world.new_manifolds.count = 0;

    return true;
}

// A 64-bit FNV-1a hash of every body's identity, pose, velocity and sleep state, in dense order.
// Two worlds that ran the same inputs have the same hash at every step.
state_hash :: (world: *Physics_World) -> u64 {
    h: u64 = 0xcbf29ce484222325;
    s := *world.bodies;

    for i: 0..s.id.count - 1 {
        hash_u32(*h, s.id[i].index);
        hash_u32(*h, s.id[i].generation);
        hash_vec(*h, s.com[i]);
        hash_u32(*h, bits_of(s.rot[i].x));
        hash_u32(*h, bits_of(s.rot[i].y));
        hash_u32(*h, bits_of(s.rot[i].z));
        hash_u32(*h, bits_of(s.rot[i].w));
        hash_vec(*h, s.lin_vel[i]);
        hash_vec(*h, s.ang_vel[i]);
        hash_u32(*h, cast(u32) s.flags[i]);
    }

    return h;
}

#scope_module

// The bits of a float.
bits_of :: inline (f: float) -> u32 {
    v := f;
    return (cast(*u32) *v).*;
}

// Mixes four bytes into an FNV-1a hash.
hash_u32 :: (h: *u64, v: u32) {
    for k: 0..3 {
        h.* ^= (cast(u64) (v >> cast(u32) (k * 8))) & 0xFF;
        h.* *= 0x100000001b3;
    }
}

// Mixes a vector's bits into the hash.
hash_vec :: (h: *u64, v: Vec3) {
    hash_u32(h, bits_of(v.x));
    hash_u32(h, bits_of(v.y));
    hash_u32(h, bits_of(v.z));
}
