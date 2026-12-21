// The world: storage for bodies, shapes, broadphase proxies, contacts and joints, and the API to
// create, change and destroy them.
//
// Bodies live in dense structure-of-arrays tables (one array per property), so the solver's loops
// read straight through memory. A `Body2D_Id` is a generational handle: `slot_dense` maps its slot
// to the body's current dense index, which changes when another body is destroyed, so keep ids,
// not indices. Dense order depends only on the order of creates and destroys, which keeps
// simulations reproducible.

#scope_export

// The world. Create it with [create_world] and close it with [close_world]. The fields are
// readable (the editor and tests do), but change a world only through the procedures in this
// module.
World2D :: struct {
    settings: Settings2D;
    stats: Stats2D;

    // What happened in the last step; cleared at the start of each [step] or [update].
    events: [..] Event2D;

    // Time left over after the fixed steps [update] has run.
    accumulator: float;

    // The allocator all of the world's arrays use; it counts allocation calls.
    alloc: Allocator;
    counter: Alloc_Counter;

    // Body slots: handle index to dense index, generation, and slots free for reuse.
    slot_dense: [..] s32;
    slot_gen: [..] u32;
    free_slots: [..] s32;
    // A body or joint slot whose generation has reached this is retired when released: it is not reused, so a
    // stale handle never turns valid again. Lower it before the first body or joint is added to retire slots sooner.
    generation_limit: u32 = 0xffffffff;

    // Dense body table, one array per property.
    body_slot: [..] s32;
    pos: [..] Vec2;
    rot: [..] Rot2;
    vel: [..] Vec2;
    ang_vel: [..] float;
    force: [..] Vec2;
    torque: [..] float;
    mass: [..] float;
    inv_mass: [..] float;
    inv_inertia: [..] float;
    lin_damp: [..] float;
    ang_damp: [..] float;
    grav_scale: [..] float;
    local_center: [..] Vec2;
    kind: [..] Body_Kind2D;
    flags: [..] u8;
    sleep_time: [..] float;
    sleep_island: [..] s32;
    user_data: [..] u64;
    shape: [..] Body_Shape2D;

    // Points of all chain shapes.
    chain_points: [..] Vec2;

    // Broadphase.
    tree: Bvh(2, float32, s32); // each proxy's fattened box, by proxy id
    proxies: [..] Proxy2D;
    free_proxies: [..] s32;

    // Contacts, sorted by key, and the same list while it is rebuilt each step.
    contacts: [..] Contact2D;
    contacts_next: [..] Contact2D;

    // Joint slots; joints with `alive` false are free.
    joints: [..] Joint2D;
    free_joints: [..] s32;

    next_sleep_id: s32 = 1;

    // Length of the step being solved.
    step_dt: float;

    // Step scratch, reused every step so a steady-state step allocates nothing.
    pair_keys: [..] u64;
    sort_scratch: [..] u64;
    query_buf: [..] s32;
    pos_start: [..] Vec2;
    rot_start: [..] Rot2;
    body_local: [..] s32;
    island_of: [..] s32;
    uf_parent: [..] s32;
    islands: [..] Island2D;
    island_bodies: [..] s32;
    island_contacts: [..] s32;
    island_joints: [..] s32;
    counts_scratch: [..] s32;
    states: [..] Body_State;
    contact_constraints: [..] Contact_Constraint;
    state_buffer: [..] u8;
    hit_buffer: [..] s32;
}

// Counts allocator calls, then passes them on.
Alloc_Counter :: struct {
    parent: Allocator;
    calls: s64;
}

// The convex shape or chain attached to a body, with its material. Convex shape vertices are
// relative to the body's center of mass.
Body_Shape2D :: struct {
    kind: Shape_Kind2D;
    poly: Poly2D;
    chain_first: s32;
    chain_count: s32;
    loop: bool;
    one_sided: bool;
    sensor: bool;
    one_way: bool;
    friction: float;
    restitution: float;
    layer: u32;
    mask: u32;

    // Largest distance from the center of mass to any point of the shape.
    extent: float;
    proxy_first: s32 = -1;
    proxy_count: s32;
}

// A leaf of the broadphase tree: one convex piece of a shape (a chain has one per segment).
Proxy2D :: struct {
    // The fattened box stored in the tree.
    aabb: Aabb2;
    slot: s32 = -1; // the body's slot, or -1 for a free proxy
    child: s32;

    // The next proxy of the same body, or -1.
    next: s32 = -1;
}

CONTACT_TOUCHING :: cast(u8) 1;
CONTACT_SENSOR :: cast(u8) 2;
CONTACT_OVERLAP :: cast(u8) 4;
CONTACT_CHANGED :: cast(u8) 8;
CONTACT_BEGAN :: cast(u8) 16;
CONTACT_UPDATED :: cast(u8) 32;

// A pair of proxies whose fat boxes overlap, with its manifold and the impulses that warm-start
// the solver. `proxy_a` is the lower proxy id, and the manifold normal points from A to B.
Contact2D :: struct {
    key: u64;
    proxy_a: s32;
    proxy_b: s32;
    slot_a: s32;
    slot_b: s32;
    child_a: s32;
    child_b: s32;
    flags: u8;
    friction: float;
    restitution: float;
    manifold: Manifold2D;
}

// A joint in the joint table.
Joint2D :: struct {
    alive: bool;
    generation: u32 = 1;
    def: Joint_Def2D;
    slot_a: s32 = -1;
    slot_b: s32 = -1;

    // Impulses kept between steps for warm starting.
    linear_impulse: Vec2;
    angular_impulse: float;
    motor_impulse: float;
    lower_impulse: float;
    upper_impulse: float;
    spring_impulse: float;
    axial_impulse: float;

    // Per-step values, rebuilt by the solver.
    sa: s32;
    sb: s32;
    anchor_a: Vec2;
    anchor_b: Vec2;
    delta_center: Vec2;
    axis0: Vec2;
    qa0: Rot2;
    qb0: Rot2;
    ref_rot: Rot2;
    axial_mass: float;
    mass_a: float;
    mass_b: float;
    inertia_a: float;
    inertia_b: float;
    soft_bias_rate: float;
    soft_mass_scale: float;
    soft_impulse_scale: float;
}

// Bodies the solver works with during a step. Each island has a private copy of the bodies it
// touches, so islands never share writable memory.
Body_State :: struct {
    v: Vec2;
    w: float;
    dp: Vec2;
    dq: Rot2;
    inv_m: float;
    inv_i: float;
}

// A connected group of awake dynamic bodies (through touching contacts and joints) with the
// ranges of its bodies, contacts, joints and solver states in the world's index arrays.
Island2D :: struct {
    body_begin: s32;
    body_count: s32;
    contact_begin: s32;
    contact_count: s32;
    joint_begin: s32;
    joint_count: s32;
    state_begin: s32;
    state_count: s32;
}

BODY_AWAKE :: cast(u8) 1;
BODY_BULLET :: cast(u8) 2;
BODY_ALLOW_SLEEP :: cast(u8) 4;
BODY_FIXED_ROTATION :: cast(u8) 8;

// A new world with the given settings. Close it with [close_world].
//
// ```jai
// world := create_world();
// defer close_world(world);
// ground := add_body(world, .{ kind = .STATIC }, box_shape(10, 0.5));
// assert(is_valid(world, ground));
// ```
create_world :: (settings := Settings2D.{}) -> *World2D {
    w := New(World2D);
    w.settings = settings;
    w.counter.parent = context.allocator;
    w.alloc = .{ alloc_counter_proc, *w.counter };
    w.query_buf.allocator = w.alloc;
    build(*w.tree, .[], allocator = w.alloc);

    return w;
}

// Sizes the world's buffers for up to `bodies` bodies and `contacts` contacts, so that stepping
// them allocates nothing. Worlds grow their buffers on demand (by doubling) when this is not
// called, and then stop allocating once they have seen their largest scene.
//
// ```jai
// world := create_world();
// defer close_world(world);
// reserve_capacity(world, 100, 400);
// ```
reserve_capacity :: (w: *World2D, bodies: int, contacts: int) {
    a := w.alloc;

    reserve_to(*w.slot_dense, bodies, a);
    reserve_to(*w.slot_gen, bodies, a);
    reserve_to(*w.free_slots, bodies, a);
    reserve_to(*w.body_slot, bodies, a);
    reserve_to(*w.pos, bodies, a);
    reserve_to(*w.rot, bodies, a);
    reserve_to(*w.vel, bodies, a);
    reserve_to(*w.ang_vel, bodies, a);
    reserve_to(*w.force, bodies, a);
    reserve_to(*w.torque, bodies, a);
    reserve_to(*w.mass, bodies, a);
    reserve_to(*w.inv_mass, bodies, a);
    reserve_to(*w.inv_inertia, bodies, a);
    reserve_to(*w.lin_damp, bodies, a);
    reserve_to(*w.ang_damp, bodies, a);
    reserve_to(*w.grav_scale, bodies, a);
    reserve_to(*w.local_center, bodies, a);
    reserve_to(*w.kind, bodies, a);
    reserve_to(*w.flags, bodies, a);
    reserve_to(*w.sleep_time, bodies, a);
    reserve_to(*w.sleep_island, bodies, a);
    reserve_to(*w.user_data, bodies, a);
    reserve_to(*w.shape, bodies, a);
    reserve_to(*w.proxies, bodies * 2, a);
    reserve_to(*w.free_proxies, bodies * 2, a);
    reserve_to(*w.pos_start, bodies, a);
    reserve_to(*w.rot_start, bodies, a);
    reserve_to(*w.body_local, bodies, a);
    reserve_to(*w.island_of, bodies, a);
    reserve_to(*w.uf_parent, bodies, a);
    reserve_to(*w.islands, bodies, a);
    reserve_to(*w.island_bodies, bodies, a);
    reserve_to(*w.states, bodies + contacts * 2, a);
    reserve_to(*w.contacts, contacts, a);
    reserve_to(*w.contacts_next, contacts, a);
    reserve_to(*w.pair_keys, contacts * 2, a);
    reserve_to(*w.sort_scratch, contacts * 2, a);
    reserve_to(*w.island_contacts, contacts, a);
    reserve_to(*w.contact_constraints, contacts, a);
    reserve_to(*w.query_buf, bodies, a);
    reserve_to(*w.events, contacts * 2, a);
    reserve_to(*w.joints, bodies, a);
    reserve_to(*w.island_joints, bodies, a);
}

// Frees the world and everything in it.
close_world :: (w: *World2D) {
    array_free(w.events);
    array_free(w.slot_dense);
    array_free(w.slot_gen);
    array_free(w.free_slots);
    array_free(w.body_slot);
    array_free(w.pos);
    array_free(w.rot);
    array_free(w.vel);
    array_free(w.ang_vel);
    array_free(w.force);
    array_free(w.torque);
    array_free(w.mass);
    array_free(w.inv_mass);
    array_free(w.inv_inertia);
    array_free(w.lin_damp);
    array_free(w.ang_damp);
    array_free(w.grav_scale);
    array_free(w.local_center);
    array_free(w.kind);
    array_free(w.flags);
    array_free(w.sleep_time);
    array_free(w.sleep_island);
    array_free(w.user_data);
    array_free(w.shape);
    array_free(w.chain_points);
    free(*w.tree);
    array_free(w.proxies);
    array_free(w.free_proxies);
    array_free(w.contacts);
    array_free(w.contacts_next);
    array_free(w.joints);
    array_free(w.free_joints);
    array_free(w.pair_keys);
    array_free(w.sort_scratch);
    array_free(w.query_buf);
    array_free(w.pos_start);
    array_free(w.rot_start);
    array_free(w.body_local);
    array_free(w.island_of);
    array_free(w.uf_parent);
    array_free(w.islands);
    array_free(w.island_bodies);
    array_free(w.island_contacts);
    array_free(w.island_joints);
    array_free(w.counts_scratch);
    array_free(w.states);
    array_free(w.contact_constraints);
    array_free(w.state_buffer);
    array_free(w.hit_buffer);
    free(w);
}

// Number of bodies in the world.
body_count :: (w: *World2D) -> int {
    return w.pos.count;
}

// The handle of the body at dense index `i` (0 to `body_count - 1`), in the world's stable order.
body_at :: (w: *World2D, i: int) -> Body2D_Id {
    slot := w.body_slot[i];

    return .{ cast(u32) slot, w.slot_gen[slot] };
}

// Whether the handle names a living body of this world.
//
// ```jai
// world := create_world();
// defer close_world(world);
// b := add_body(world, .{}, circle_shape(1));
// assert(is_valid(world, b));
// destroy_body(world, b);
// assert(!is_valid(world, b));
// ```
is_valid :: (w: *World2D, id: Body2D_Id) -> bool {
    return dense_of(w, id) >= 0;
}

// The dense index of a body, or -1 when the handle is stale.
dense_of :: (w: *World2D, id: Body2D_Id) -> s32 {
    if id.generation == 0 || id.index >= cast(u32) w.slot_gen.count return -1;
    if w.slot_gen[id.index] != id.generation return -1;

    return w.slot_dense[id.index];
}

// The handle of the body in a slot.
slot_id :: (w: *World2D, slot: s32) -> Body2D_Id {
    if slot < 0 return .{};

    return .{ cast(u32) slot, w.slot_gen[slot] };
}

#scope_module

// Appends `item`, giving a fresh array `alloc` as its allocator.
push :: (arr: *[..] $T, item: T, alloc: Allocator) {
    if !arr.allocator.proc arr.allocator = alloc;
    array_add(arr, item);
}

// Makes sure the array can hold `n` items without growing, with `alloc` as its allocator.
reserve_to :: (arr: *[..] $T, n: s64, alloc: Allocator) {
    if !arr.allocator.proc arr.allocator = alloc;
    if n > arr.allocated array_reserve(arr, n);
}

// Makes the array hold `n` items, zero-filled where it grew, with `alloc` as its allocator.
set_count :: (arr: *[..] $T, n: s64, alloc: Allocator) {
    if !arr.allocator.proc arr.allocator = alloc;
    if n > arr.allocated array_reserve(arr, max(n, max(arr.allocated * 2, 16)));
    if n > arr.count array_resize(arr, n);
    else arr.count = n;
}

// Fills `w.query_buf` with the proxies whose fattened boxes overlap `box`, in no particular order.
query_tree :: (w: *World2D, box: Aabb2) {
    w.query_buf.count = 0;
    query(*w.tree, box, *w.query_buf);
}

alloc_counter_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    c := cast(*Alloc_Counter) data;
    if mode == .ALLOCATE || mode == .RESIZE c.calls += 1;

    return c.parent.proc(mode, size, old_size, old_memory, c.parent.data);
}

is_awake :: inline (w: *World2D, i: s32) -> bool {
    return (w.flags[i] & BODY_AWAKE) != 0;
}

// Whether body `i` is simulated this step: awake and not static.
is_mover :: inline (w: *World2D, i: s32) -> bool {
    return w.kind[i] != .STATIC && (w.flags[i] & BODY_AWAKE) != 0;
}

// Removes element `i` from a dense array by moving the last element into its place.
swap_remove :: (arr: *[..] $T, i: s64) {
    arr.*[i] = arr.*[arr.count - 1];
    arr.count -= 1;
}

// A centered transform of body `i`.
body_xf :: inline (w: *World2D, i: s32) -> Xf2D {
    return .{ w.pos[i], w.rot[i] };
}
