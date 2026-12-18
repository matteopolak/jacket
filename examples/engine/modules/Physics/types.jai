// Public types of the physics module: handles, settings, descriptions, events and counters.

// A handle to a body. `generation` 0 is never used by a live body, so `.{}` is invalid. A handle
// stays safe to hold after its body is removed: lookups with it fail instead of finding another body.
Body_Id :: struct {
    index: u32;
    generation: u32;
}

operator == :: (a: Body_Id, b: Body_Id) -> bool {
    return a.index == b.index && a.generation == b.generation;
}

operator != :: (a: Body_Id, b: Body_Id) -> bool {
    return !(a == b);
}

// Whether the handle could name a body (it may still be stale; ask the world with `is_valid`).
is_set :: (id: Body_Id) -> bool {
    return id.generation != 0;
}

// A handle to a shape made with one of the `create_shape_*` procedures.
Shape_Id :: struct {
    index: u32;
}

operator == :: (a: Shape_Id, b: Shape_Id) -> bool {
    return a.index == b.index;
}

// A handle to a joint.
Joint_Id :: struct {
    index: u32;
    generation: u32;
}

operator == :: (a: Joint_Id, b: Joint_Id) -> bool {
    return a.index == b.index && a.generation == b.generation;
}

// How a body takes part in the simulation.
Body_Kind :: enum u8 {
    DYNAMIC; // moved by forces, gravity and contacts
    KINEMATIC; // moved by its velocity only; pushes dynamic bodies, is never pushed
    STATIC; // never moves
}

// Every tunable of the simulation. The `@range` notes are the bounds the editor's sliders use.
//
// ```jai
// settings := Physics_Settings.{ gravity = .{ 0, -3.7, 0 }, velocity_iterations = 12 };
// world := create_world(settings);
// ```
Physics_Settings :: struct {
    gravity: Vec3 = .{ 0, -9.81, 0 }; @range(-50,50)
    fixed_dt: float = 1.0 / 60.0; @range(0.001,0.05)
    max_substeps: s32 = 8; @range(1,32)
    solver_substeps: s32 = 4; @range(1,16)
    velocity_iterations: s32 = 1; @range(1,50)
    relax_iterations: s32 = 1; @range(0,10)
    contact_hertz: float = 30; @range(1,120)
    contact_damping_ratio: float = 10; @range(0,30)
    contact_push_speed: float = 3; @range(0.1,20)
    joint_baumgarte: float = 0.2; @range(0,1)
    linear_slop: float = 0.005; @range(0,0.1)
    max_correction: float = 0.2; @range(0.01,1)
    restitution_threshold: float = 1.0; @range(0,10)
    contact_margin: float = 0.04; @range(0,0.5)
    fat_aabb_margin: float = 0.1; @range(0,1)
    sleep_linear_threshold: float = 0.05; @range(0,1)
    sleep_angular_threshold: float = 0.05; @range(0,1)
    sleep_time: float = 0.5; @range(0,5)
    max_linear_speed: float = 500; @range(1,2000)
    max_angular_speed: float = 60; @range(1,500)
    ccd_min_travel: float = 0.5; @range(0.05,1)
    warm_start_factor: float = 1.0; @range(0,1)
    sleeping_enabled: bool = true;
    ccd_enabled: bool = true;
    warm_start: bool = true;
    report_stay_events: bool = false;

    // When set, called to solve `count` independent islands: `work(i, data)` for every `i` in
    // [0, count), in any order and on any thread. The result is identical to the serial path.
    parallel_for: (count: int, data: *void, work: (index: int, data: *void)) = null;
}

// What `add_body` needs. Everything but the shape has a default.
//
// ```jai
// shape := create_shape_sphere(world, 0.5);
// ball := add_body(world, .{ shape = shape, position = .{ 0, 5, 0 } });
// ```
Body_Desc :: struct {
    shape: Shape_Id;
    kind: Body_Kind = .DYNAMIC;
    position: Vec3;
    rotation: Quat;
    linear_velocity: Vec3;
    angular_velocity: Vec3;
    density: float = 1;
    friction: float = 0.5;
    restitution: float = 0;
    linear_damping: float = 0.01;
    angular_damping: float = 0.05;
    gravity_scale: float = 1;
    layer: u32 = 1;
    mask: u32 = 0xFFFF_FFFF;
    user_data: u64;
    sensor: bool;
    ccd: bool;
    lock_rotation: bool;
    allow_sleep: bool = true;
    start_asleep: bool;
}

// Which bodies a query may hit.
Query_Filter :: struct {
    mask: u32 = 0xFFFF_FFFF; // hits bodies whose `layer` is in the mask
    exclude: Body_Id; // never hits this body
    include_sensors: bool;
}

// The closest thing a ray found.
Ray_Hit :: struct {
    hit: bool;
    body: Body_Id;
    point: Vec3;
    normal: Vec3;
    distance: float;
    feature: s32; // triangle or face index, -1 if the shape has none
}

// The first thing a shape cast found. `distance` is how far the shape moved before touching.
Cast_Hit :: struct {
    hit: bool;
    body: Body_Id;
    point: Vec3;
    normal: Vec3;
    distance: float;
}

// What happened to a pair of bodies in the last step.
Contact_Event_Kind :: enum u8 {
    BEGIN;
    STAY;
    END;
    TRIGGER_ENTER;
    TRIGGER_EXIT;
}

// One contact or trigger event. `normal` points from `a` to `b`.
Contact_Event :: struct {
    kind: Contact_Event_Kind;
    a: Body_Id;
    b: Body_Id;
    point: Vec3;
    normal: Vec3;
    impulse: float;
}

// Counters of the last `step`. Tests and the editor read them; the work counted is the work done.
Physics_Stats :: struct {
    substeps: s32;
    bodies: s32;
    bodies_awake: s32;
    pairs_tested: s32; // broadphase candidates: overlapping fat boxes, and triangle boxes tested against meshes
    pairs_overlapping: s32; // pairs whose boxes overlapped and went to the narrowphase
    manifolds: s32;
    contacts: s32;
    islands: s32;
    islands_awake: s32;
    solver_iterations: s32; // solver passes made over contacts: substeps times iterations, per island
    ccd_sweeps: s32;
    allocations_this_step: s32;
}
