// The public data types of the 2D physics module: ids, settings, statistics, events, body and
// joint descriptions.

#scope_export

// A handle to a body. The generation makes a stale handle (one whose body was destroyed) fail
// [is_valid] instead of pointing at whatever reused the slot. The zero handle is never valid.
Body2D_Id :: struct {
    index: u32;
    generation: u32;
}

// A handle to a joint; like [Body2D_Id] it goes stale when the joint is destroyed.
Joint2D_Id :: struct {
    index: u32;
    generation: u32;
}

// How a body moves.
Body_Kind2D :: enum u8 {
    // Never moves; any number of them may overlap.
    STATIC;

    // Moves with the velocity you give it, pushes dynamic bodies, is never pushed.
    KINEMATIC;

    // Fully simulated: gravity, forces, collisions and joints move it.
    DYNAMIC;
}

// How to run the solver's per-island work in parallel: call `work(i, data)` for every `i` in
// `0..count - 1`, in any order and on any threads, and return when all are done. The default
// (null) runs them in order on the calling thread. Results are identical either way.
//
// ```jai
// run_serially :: (count: int, data: *void, work: (index: int, data: *void)) {
//     for 0..count - 1 work(it, data);
// }
//
// settings.parallel_for = run_serially;
// ```
Parallel_For2D :: #type (count: int, data: *void, work: (index: int, data: *void));

// Every tunable of the simulation. Each has a default that works for bodies about a meter in size
// moving at a few meters per second; the editor shows the annotated ones as sliders.
Settings2D :: struct {
    gravity: Vec2 = .{ 0, -10 };

    // Seconds per `step` when no time is given, and per fixed step of `update`.
    fixed_dt: float = 0.016666668; @range(0.001,0.1)

    // Solver sub-steps per step: more is stiffer and more accurate, and costs linearly.
    sub_steps: int = 4; @range(1,16)

    // Velocity solves per sub-step.
    solver_iterations: int = 1; @range(1,8)

    // Relaxation passes per sub-step, which remove the energy the soft constraints added.
    relax_iterations: int = 1; @range(0,8)

    // How stiff contacts are, as a spring frequency.
    contact_hertz: float = 30; @range(1,120)

    // How strongly contact springs are damped.
    contact_damping_ratio: float = 10; @range(0,20)

    // Stiffness of joints' position constraints.
    joint_hertz: float = 60; @range(1,240)

    // Damping of joints' position constraints.
    joint_damping_ratio: float = 2; @range(0,20)

    // The fastest speed contacts push overlapping bodies apart at.
    contact_push_velocity: float = 3; @range(0.1,20)

    // Approach speed below which bounces are ignored.
    restitution_threshold: float = 1; @range(0,10)

    // Speed limits that keep the simulation from blowing up.
    max_linear_speed: float = 400; @range(1,1000)

    // Penetration the solver tolerates, so resting contacts stay touching.
    linear_slop: float = 0.005; @range(0.0001,0.05)

    // Contacts are created this far before touching so fast bodies do not tunnel into resting ones.
    speculative_distance: float = 0.02; @range(0.001,0.2)

    // How far shapes' boxes in the broadphase are grown; larger means fewer tree updates.
    aabb_margin: float = 0.1; @range(0,1)

    // Speed under which a body counts as resting.
    sleep_threshold: float = 0.05; @range(0,1)

    // Seconds an island must rest before it goes to sleep.
    time_to_sleep: float = 0.5; @range(0,5)

    enable_sleep: bool = true;
    enable_warm_starting: bool = true;

    // Stop fast bodies marked as bullets from passing through static shapes.
    enable_continuous: bool = true;

    // Fixed steps `update` runs for one frame, at most, so a stalled frame cannot spiral.
    max_steps_per_update: int = 8; @range(1,32)

    parallel_for: Parallel_For2D;
}

// Counters for the last `step`. All of them count work, never time.
Stats2D :: struct {
    bodies: s64;
    awake_bodies: s64;
    proxies: s64;
    contacts: s64;
    touching_contacts: s64;
    islands: s64;
    joints: s64;

    // Candidates the broadphase found: proxies whose fattened boxes overlap a moving one's.
    pairs_tested: s64;

    // Pairs the broadphase reported to the narrowphase.
    pairs_found: s64;

    // Manifolds computed.
    manifolds: s64;

    // Constraint solves (contact and joint) done in the last step.
    solver_iterations: s64;

    // Continuous-collision queries that ran.
    ccd_tests: s64;

    // Heap allocations made while stepping. Zero once the world's buffers are big enough.
    allocations: s64;

    // Steps taken since the world was created.
    steps: s64;
}

// What kind of thing an [Event2D] reports.
Event_Kind2D :: enum u8 {
    BEGIN_TOUCH;
    END_TOUCH;
    SENSOR_BEGIN;
    SENSOR_END;
}

// Something that happened during a step. For contacts, `a` and `b` are the two bodies, and `normal`
// and `point` describe the contact on a begin event. For sensors, `a` is the sensor's body and `b`
// the body that entered or left it.
Event2D :: struct {
    kind: Event_Kind2D;
    a: Body2D_Id;
    b: Body2D_Id;
    normal: Vec2;
    point: Vec2;
}

// How to create a body. Everything has a sensible default.
//
// ```jai
// def := Body_Def2D.{ kind = .DYNAMIC, position = Vec2.{ 0, 5 } };
// ```
Body_Def2D :: struct {
    kind: Body_Kind2D = .DYNAMIC;

    // Where the body's origin is, and its angle in radians.
    position: Vec2;
    angle: float;
    linear_velocity: Vec2;
    angular_velocity: float;

    // Slows the body down in proportion to its speed.
    linear_damping: float;
    angular_damping: float;

    // Scales gravity for this body.
    gravity_scale: float = 1;

    // The body never rotates.
    fixed_rotation: bool;

    // A fast body that must not tunnel through static shapes.
    bullet: bool;

    // Starts awake; an asleep body wakes when something touches it.
    awake: bool = true;
    allow_sleep: bool = true;

    // Free for the game to use.
    user_data: u64;
}

// What a shape is made of and how it behaves in collisions.
Material2D :: struct {
    density: float = 1;
    friction: float = 0.6;
    restitution: float;

    // The shape is in these layers (bits) and collides with shapes in the `mask` layers, both ways.
    layer: u32 = 1;
    mask: u32 = 0xffffffff;

    // A sensor reports overlaps through events but never pushes anything.
    sensor: bool;

    // Collides only with bodies landing on it from above (along its local up axis).
    one_way: bool;
}

// The kinds of joint.
Joint_Kind2D :: enum u8 {
    // Pins two bodies together at a point; optionally limited and motorized.
    REVOLUTE;

    // Lets body B slide along an axis fixed in body A; optionally limited and motorized.
    PRISMATIC;

    // Keeps two points a distance apart, rigidly, as a spring, or between limits.
    DISTANCE;

    // Glues two bodies together.
    WELD;

    // Pulls a point on a body towards a target in the world, for dragging bodies in the editor.
    MOUSE;
}

// How to create a joint. Prefer the helper constructors [revolute_joint_def], [prismatic_joint_def],
// [distance_joint_def], [weld_joint_def] and [mouse_joint_def], which fill the anchors in from
// world positions.
Joint_Def2D :: struct {
    kind: Joint_Kind2D;
    body_a: Body2D_Id;
    body_b: Body2D_Id;

    // The anchor in each body's frame (relative to the body's origin).
    local_anchor_a: Vec2;
    local_anchor_b: Vec2;

    // Prismatic: the slide axis in body A's frame. Unit length.
    local_axis_a: Vec2 = .{ 1, 0 };

    // Revolute, prismatic and weld: the angle of B minus the angle of A that the joint holds at rest.
    reference_angle: float;

    // Let the two bodies collide with each other.
    collide_connected: bool;

    // Revolute: angle limits in radians within (-PI, PI). Prismatic: translation limits in meters.
    enable_limit: bool;
    lower: float;
    upper: float;

    // Revolute: motor speed in radians per second and its torque limit. Prismatic: speed in meters
    // per second and force limit.
    enable_motor: bool;
    motor_speed: float;
    max_motor: float = 1000;

    // Distance: the rest length, and the range the length may stay within.
    length: float = 1;
    min_length: float = 1;
    max_length: float = 1;

    // Distance: a soft spring towards `length` instead of a rigid rod.
    enable_spring: bool;

    // Spring (distance, weld) stiffness and damping. Zero hertz on a weld means rigid.
    hertz: float;
    damping_ratio: float = 1;

    // Mouse: the world position the body is pulled to and the most force it may use.
    target: Vec2;
    max_force: float = 1000;
}

// Two handles are equal when they name the same body of the same generation.
operator == :: (a: Body2D_Id, b: Body2D_Id) -> bool {
    return a.index == b.index && a.generation == b.generation;
}

// Two handles are equal when they name the same joint of the same generation.
operator == :: (a: Joint2D_Id, b: Joint2D_Id) -> bool {
    return a.index == b.index && a.generation == b.generation;
}
