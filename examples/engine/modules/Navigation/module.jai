// Navigation in plain Jai: a navmesh baker, path queries and a crowd of agents. Like the physics
// module it has no native code and no libm calls in the simulation, so it builds for every target
// (wasm included) and the same input gives the same bits everywhere.
//
// - Bake: world-space triangles (and optional boxes that block or repaint the floor) are rasterized
//   into a heightfield of spans, filtered by slope, ledges and headroom, eroded by the agent radius
//   and cut into rectangles that follow the floor's slope. Floors above each other (bridges, ramps)
//   are separate spans, so they stay separate polygons. The mesh can be baked in tiles, and one
//   area can be baked again.
// - Queries: nearest polygon, A* over polygons with per-area costs, string pulling to a straight
//   path, rays along the surface, constrained movement, random points and off-mesh links.
// - Crowd: agents that follow a path, slow down at the goal, avoid each other and dynamic obstacles
//   by sampling velocities, are kept apart, and stay on the mesh.
// - Debug: every structure can be written as plain lines.
//
// ```jai
// #import "Extensions/Linear";
// #import,dir "../Engine_Math";
// #import,dir "../Navigation";
//
// // A 10 x 10 floor, two triangles.
// vertices := Vec3.[.{ 0, 0, 0 }, .{ 10, 0, 0 }, .{ 10, 0, 10 }, .{ 0, 0, 10 }];
// indices := s32.[0, 2, 1, 0, 3, 2];
// mesh := bake_navmesh(.{ vertices = vertices, indices = indices }, .{});
// defer close(mesh);
//
// query := create_query(mesh);
// defer close(query);
// path: [..] Vec3;
// defer array_free(path);
// find_path_points(query, .{ 1, 0, 1 }, .{ 9, 0, 9 }, .{}, *path);
// ```
//
// One mesh is baked for one agent size (`Nav_Build_Settings.agent_radius` and `agent_height`);
// agents of other sizes need their own mesh. Every tunable of the bake is in `Nav_Build_Settings`
// and of the crowd in `Nav_Crowd_Settings`; both carry `@range` notes for editor sliders.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Color";
#import,dir "../Engine_Math";

#load "types.jai";
#load "bake.jai";
#load "build.jai";
#load "mesh.jai";
#load "query.jai";
#load "path.jai";
#load "state.jai";
#load "debug.jai";
#load "crowd.jai";
#load "crowd_debug.jai";
