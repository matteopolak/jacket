// Finding the things near a point, inside a box or camera view, or along a ray, without testing
// every one. Two structures share one idea: each item is a handle you choose (an integer, an
// index, a pointer) plus an [Aabb] from `Extensions/Geometry`, and a query returns the handles
// whose boxes meet a shape. You keep the real objects; these structures only narrow the search.
// Both work in 2D and 3D, with `float32` or `float64`, and take an allocator you choose. They
// keep no global state.
//
// ## Which one
//
// - [Grid]: a uniform grid. Items are inserted, moved and deleted one at a time, in constant time
//   each. Best when items are about the same size and move every frame: crowds, bullets, particles.
//   Pick a cell about the size of a typical item. It has no bounds, so the world can be any size.
// - [Bvh]: a tree of boxes built over a fixed set. It adapts to uneven sizes and clusters, and it
//   answers ray casts and frustum queries fast. Best for level geometry and anything mostly
//   still. After items move, [refit] fixes the boxes in one pass, and [rebuild] restores quality.
//
// ## Queries
//
// - `query(*s, shape, *results)` adds the handle of every item whose box overlaps `shape` (a box,
//   sphere, oriented box, capsule, segment or triangle), and [query_radius] is the sphere case.
// - [query_frustum] on a [Bvh] adds the items whose boxes may be in a camera's view.
// - [raycast] on a [Bvh] gives the nearest item along a ray, using your exact test; [raycast_boxes]
//   uses the boxes alone.
//
// `results` is an array you own: queries only append to it, so clear it with `results.count = 0`
// between calls to reuse its memory. Results come in no particular order, each once.
//
// ## A worked example: picking
//
// Build a tree over the boxes of everything in the scene, cast the camera's ray through it, and
// let the tree call your exact test only for the few boxes the ray meets, nearest first.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// Scene :: struct {
//     triangles: [3] Triangle3;
// }
//
// // The exact test for one handle: the ray against that item's triangle.
// exact :: (handle: int, ray: Ray3, limit: float32, data: *void) -> float32, bool {
//     scene := cast(*Scene) data;
//     hit, ok := raycast(ray, scene.triangles[handle], limit);
//     return hit.distance, ok;
// }
//
// scene := Scene.{ triangles = .[
//     .{ Vec3.{ -1, -1, 0 }, Vec3.{ 1, -1, 0 }, Vec3.{ 0, 1, 0 } },
//     .{ Vec3.{ -1, -1, -4 }, Vec3.{ 1, -1, -4 }, Vec3.{ 0, 1, -4 } },
//     .{ Vec3.{ 8, 8, 0 }, Vec3.{ 9, 8, 0 }, Vec3.{ 8, 9, 0 } },
// ] };
//
// items: [3] Bvh_Item(3, float32, int);
// for scene.triangles items[it_index] = .{ it_index, bounds(it) };
// bvh: Bvh(3, float32, int);
// build(*bvh, items);
// defer deinit(*bvh);
//
// // A ray from the camera down the -Z axis meets the first two triangles.
// ray := Ray3.{ origin = Vec3.{ 0, 0, 10 }, direction = Vec3.NEG_Z };
// handle, distance, found := raycast(*bvh, ray, exact, *scene);
// assert(found && handle == 0 && distance == 10);
//
// // The same tree answers area queries: what is near (8, 8, 0)?
// near: [..] int;
// defer array_free(near);
// query_radius(*bvh, Vec3.{ 8, 8, 0 }, 2, *near);
// assert(near.count == 1 && near[0] == 2);
// ```
//
// To cull by the camera, build `frustum_zo(Frustum, projection * view)` and call [query_frustum].
//
// ## Pitfalls
//
// - Boxes touching count as overlapping, so an item that merely shares a face with the query is
//   returned. Test the real shapes yourself when it matters.
// - A [Bvh] does not follow [move] until [refit]: queries in between can miss the moved items.
//   Move every item that moved, then refit once.
// - A [Bvh] holds a fixed set. To add or remove items, [build] again, or use a [Grid].
// - Handles must be unique within one structure. An existing handle is refused by [Grid] [insert]
//   and fails [build].
// - A [Grid] with cells much smaller than its items stores each item many times, and with cells
//   far larger than its items it degrades toward a scan. A query bigger than the number of items
//   falls back to a scan.
// - A ray's `distance` is in lengths of its `direction`. A callback gets the nearest hit so far
//   as its `limit`, and should return only hits within it.
// - An empty query box finds nothing.
//
// ## Where to look next
//
// `Extensions/Geometry` has the shapes, [overlaps] and [raycast] for the exact tests, and
// [frustum_zo] for views. `Extensions/Hash_Map` holds the handle table both structures use.

// test: timeout(120)

// ---- Types ----

// A uniform grid over items that each have an [Aabb], in `N` dimensions (2 or 3) with elements of
// type `T`, naming items by a `Handle` of your choice: an integer, an index, a pointer, or a struct
// with an equality and hash the `Hash_Map` module understands. Cells are hashed, so the grid has no
// bounds. Set it up with [init], then [insert], [move], [delete] and [query]; free it with [deinit].
// Read `count` for the number of items; the other fields are internal.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// grid: Grid(3, float32, int);
// init(*grid, 8);
// defer deinit(*grid);
// insert(*grid, 1, Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE });
// assert(grid.count == 1);
// ```
Grid :: struct(N: int, T: Type, Handle: Type) #modify {
    return shape_parameters_valid("Grid", N, T);
} {
    // The side of a cell. Read only; set by [init].
    cell_size: T;
    // Items in the grid. Read only.
    count: int;
    // The allocator the grid uses. Read only; set by [init].
    allocator: Allocator;

    // Dense item list, the position of each handle in it, and the items in each hashed cell:
    // internal.
    items: [..] Grid_Item(N, T, Handle);
    slots: Hash_Map.Map(Handle, int);
    cells: Hash_Map.Map(u64, [..] s32);
}

// An item of a [Grid]: its handle, its box and the cells the box covers. Internal.
Grid_Item :: struct(N: int, T: Type, Handle: Type) {
    handle: Handle;
    box: Aabb(N, T);
    low: Vec(N, s32);
    high: Vec(N, s32);
}

// An item to build a [Bvh] from: a handle and its box.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// item := Bvh_Item(3, float32, int).{ 7, Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE } };
// assert(item.handle == 7);
// ```
Bvh_Item :: struct(N: int, T: Type, Handle: Type) {
    handle: Handle;
    box: Aabb(N, T);
}

// A node of a [Bvh]: its box, and either the range of items it holds (a leaf, `count > 0`, items
// `first` to `first + count - 1`) or its two children (`count == 0`, at `first` and `first + 1`).
// Children are always stored after their parent. Read only.
Bvh_Node :: struct(N: int, T: Type) {
    box: Aabb(N, T);
    first: s32;
    count: s32;
}

// How [build] splits the items.
//
// ```jai
// options := Bvh_Options.{ leaf_size = 2, bins = 32 };
// assert(options.leaf_size == 2 && Bvh_Options.{}.bins == 16);
// ```
Bvh_Options :: struct {
    // The most items a leaf holds before it is split, at least 1.
    leaf_size: int = 4;
    // The number of bins the surface area heuristic tries along each axis, 2 to 64. 0 skips the
    // heuristic and halves each node at the median along its longest axis, which builds faster
    // and queries a little slower.
    bins: int = 16;
}

// A bounding volume hierarchy over a set of items with [Aabb]s, in `N` dimensions of `T`, naming
// items by a `Handle`. It is built once with [build] over a set of items, answers queries, and
// follows movement through [move] and [refit]. The set of items is fixed after the build: to add or
// remove items, build again. Read `items.count` for the number of items; the other fields are
// internal.
//
// ```jai
// #import "Extensions/Geometry";
// #import "Extensions/Linear";
// bvh: Bvh(2, float32, int);
// build(*bvh, Bvh_Item(2, float32, int).[.{ 1, Aabb2.{ min = Vec2.ZERO, max = Vec2.ONE } }]);
// defer deinit(*bvh);
// assert(bvh.items.count == 1);
// ```
Bvh :: struct(N: int, T: Type, Handle: Type) #modify {
    return shape_parameters_valid("Bvh", N, T);
} {
    // The allocator the tree uses. Read only; set by [build].
    allocator: Allocator;

    // The tree and its items, with the position of each handle: internal.
    nodes: [..] Bvh_Node(N, T);
    items: [..] Bvh_Item(N, T, Handle);
    slots: Hash_Map.Map(Handle, int);
}

#load "support.jai";
#load "grid.jai";
#load "bvh.jai";
