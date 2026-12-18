// A rigid body physics engine in plain Jai: no native code, no threads of its own and no libm calls
// in the simulation, so it builds for every target (wasm included) and gives the same bits on all
// of them. It has dynamic, kinematic and static bodies, spheres, boxes, capsules, convex hulls,
// triangle meshes, heightfields and compounds, a broadphase on `Extensions/Spatial`'s tree, GJK/EPA
// and SAT narrowphase with persistent manifolds, a sequential-impulse solver with warm starting,
// joints (fixed, hinge, ball, slider, distance) with limits and motors, continuous collision,
// sleeping by islands, raycasts, shape casts and overlap queries, a character controller, state
// save/load and hashing for rollback, and debug drawing.
//
// ```jai
// #import "Extensions/Linear";
// #import,dir "../Engine_Math";
// #import,dir "../Physics";
//
// world := create_world(.{ gravity = .{ 0, -9.81, 0 } });
// defer close(world);
//
// ground := add_body(world, .{ shape = create_shape_box(world, .{ 20, 0.5, 20 }), kind = .STATIC });
// ball := add_body(world, .{ shape = create_shape_sphere(world, 0.5), position = .{ 0, 5, 0 } });
//
// for 1..120 step(world, 1.0 / 60); // runs fixed sub-steps
// print("ball y = %\n", get_position(world, ball).y);
//
// hit := raycast(world, .{ origin = .{ 0, 10, 0 }, direction = .{ 0, -1, 0 } }, 100, .{});
// for get_events(world) if it.kind == .BEGIN print("contact\n");
// ```
//
// Bodies are found by generational `Body_Id` handles and kept in dense structure-of-arrays storage;
// every tunable is in `Physics_Settings`, and `Physics_Stats` counts the work of each step.
// Its API uses `Extensions/Geometry`'s `Aabb3` and `Ray3` and `Engine_Math`'s `Transform`.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";
#import "Extensions/Color";
#import,dir "../Engine_Math";

#load "util.jai";
#load "types.jai";
#load "shapes.jai";
#load "gjk.jai";
#load "collide.jai";
#load "joints.jai";
#load "solver.jai";
#load "world.jai";
#load "step.jai";
#load "queries.jai";
#load "character.jai";
#load "state.jai";
#load "debug.jai";
