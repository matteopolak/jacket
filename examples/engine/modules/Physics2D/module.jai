// A 2D rigid-body physics engine in pure Jai: no native dependencies, deterministic, and the same
// bits natively, in the interpreter and in wasm. Simulation code uses only `+ - * /`, `sqrt`
// and the `dsin`/`dcos`/`datan2` of Engine_Math, so a fixed step gives the same state on every
// machine, which multiplayer rollback and replays rely on.
//
// Import it by name next to the 3D module:
//
// ```jai
// P2 :: #import,dir "../Physics2D";
//
// world := P2.create_world();
// defer P2.close_world(world);
//
// P2.add_body(world, .{ kind = .STATIC, position = .{ 0, -0.5 } }, P2.box_shape(20, 0.5));
// crate := P2.add_body(world, .{ position = .{ 0, 5 } }, P2.box_shape(0.5, 0.5));
//
// for 0..119 P2.step(world);
// assert(abs(P2.body_position(world, crate).y - 0.5) < 0.05);
// ```
//
// What is here:
//
// - Bodies: static, kinematic and dynamic, stored in dense structure-of-arrays tables and named
//   by generational `Body2D_Id` handles. Rotation is kept as a cosine/sine pair, so the hot
//   loops never call trigonometry. [add_body], [destroy_body], [body_position], [apply_impulse]...
// - Shapes: circle, box, convex polygon (from points, up to eight corners), capsule, and
//   segment or chain (terrain, optionally one-sided). One shape per body.
// - Broadphase: `Extensions/Spatial`'s dynamic `Bvh`, with sorted, reproducible pairs.
// - Narrowphase: separating axis plus clipping for polygons (two-point manifolds with feature
//   ids), closest-point routines for circles and capsules, and GJK for distance queries.
// - Solver: soft-constraint sequential impulses with sub-stepping, warm starting, friction,
//   restitution and speculative contacts. Islands are solved independently, so
//   `Settings2D.parallel_for` can spread them over threads with identical results.
// - Joints: revolute (limit, motor), prismatic (limit, motor), distance (rigid, rope, spring),
//   weld and mouse. See [revolute_joint_def] and the other `_def` helpers.
// - Continuous collision for bodies marked `bullet`, sleeping per island, collision layers,
//   sensors and begin/end events (`world.events`).
// - Queries: [raycast], [raycast_all], [shape_cast], [overlap_aabb], [overlap_shape],
//   [point_query], [shape_distance]. Boxes are `Extensions/Geometry`'s `Aabb2`.
// - [Character2D] and [move_character]: collide-and-slide for platformers, with ground
//   detection, slopes and one-way platforms.
// - [save_state], [load_state] and [state_hash] for rollback and desync checks; [debug_draw]
//   for line output; [Stats2D] counters (pairs tested, manifolds, solver work, allocations).
//
// Every tunable is a field of [Settings2D] (`world.settings`), annotated with `@range` for the
// editor's sliders. Stepping allocates nothing once the world's buffers are big enough; call
// [reserve_capacity] to size them up front.
//
// Limitations: one shape per body; chains are for static and kinematic bodies; ray casts and
// queries use scratch buffers in the world, so call them from one thread; the character
// controller does not push bodies or depenetrate by itself.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";
#import "Extensions/Color";
#import,dir "../Engine_Math";

#load "math2d.jai";
#load "types.jai";
#load "geometry.jai";
#load "manifold.jai";
#load "world.jai";
#load "bodies.jai";
#load "step.jai";
#load "solver.jai";
#load "joints.jai";
#load "ccd.jai";
#load "query.jai";
#load "character.jai";
#load "state.jai";
