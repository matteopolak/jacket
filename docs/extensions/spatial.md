# Spatial

`#import "Extensions/Spatial"` finds the items near a point, inside a box or view, or along a ray without testing all of them. A `Grid` handles items of similar size that move every frame, and a `Bvh` handles uneven sizes and answers ray casts. Items are a handle you choose plus an `Aabb` from [Geometry](geometry.md). Both structures work in 2D and 3D with `float32` or `float64`, take an allocator, and keep no global state.

```jai
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";

grid: Grid(2, float32, int);
init(*grid, 8);
defer free(*grid);

insert(*grid, 1, Aabb2.{Vec2.{0, 0}, Vec2.{2, 2}});
insert(*grid, 2, Aabb2.{Vec2.{40, 0}, Vec2.{42, 2}});

near: [..] int;
defer array_free(near);
query_radius(*grid, Vec2.{1, 1}, 5, *near);
// near holds 1
```

The module header in `stdlib/Extensions/Spatial/module.jai` is a longer tutorial with a picking example, and every procedure has a doc comment with a runnable example.

## Choosing a structure

| | `Grid(N, T, Handle)` | `Bvh(N, T, Handle)` |
| --- | --- | --- |
| Set of items | `insert` and `delete` | `build`, then `insert` and `delete` |
| Moving an item | `move`, immediately | `move`, immediately |
| Best for | similar-sized items that move: crowds, bullets, particles | level geometry, uneven sizes, ray casts, frustum queries |
| Bounds | none: cells are hashed | none |
| Tuning | `cell_size`: about a typical item | `Bvh_Options`: `bins` |

## Handles

A handle is any value `Extensions/Hash_Map` can key: an integer, an index, a pointer, a string or a struct with an equality and hash. It must be unique within one structure. `Grid.insert` returns false for a handle already present and keeps the first box. `build` fails an assert on a duplicate.

## Grid

- `init(*grid, cell_size, allocator)` and `free`. `clear` empties it and keeps its memory, cell lists included: refilling a cleared grid with no more items, in no more cells, than before allocates nothing.
- `insert`, `delete` and `move` return false when the handle is already present (insert) or missing (the others).
- `contains` and `box_of` look an item up by handle. `grid.count` is the number of items.

## Bvh

The tree's insertion, sibling choice and rotations follow the dynamic tree of Box2D (erincatto/box2d, MIT license, commit 178495ba); `LICENSE-box2d` holds its license.

- `build(*bvh, items, options, allocator)` builds over a slice of `Bvh_Item`. It builds with the binned surface area heuristic; `bins = 0` halves at the median instead, which builds faster and queries a little slower. A `Bvh` that was never built starts empty.
- `insert`, `delete` and `move` change the tree at once, each in about `log n` steps, and return false when the handle is already present (insert) or missing (the others). Insertion hangs the item beside the node it enlarges least and rotates subtrees to keep the tree balanced, as in Box2D's dynamic tree (MIT).
- `cost(*bvh)` is the total surface area of the inner boxes. After many edits it grows above a fresh tree's cost over the same items; `rebuild` builds again over the current boxes and restores query speed. When most items move every frame, `rebuild` per frame or a `Grid` is cheaper than moving them one by one.
- `contains` and `free` as for the grid. `bvh.items.count` is the number of items.
- `visit_boxes(*bvh, callback, data)` calls `callback(box, leaf, data)` for every box in the tree, the root first and each parent before its children, to draw the tree.
- `export_gpu(*bvh, *nodes, *indices, leaf_size)` replaces `nodes` (an array of `Bvh_Gpu_Node`, 32 bytes each, std430-friendly: box, then `first` and `count`) and `indices` (`u32` positions in `bvh.items`) with the tree as flat arrays for a GPU buffer, root first. A node with `count` 0 is inner, with children `first` and `first + 1`; otherwise it is a leaf of `count` entries of `indices` from `first`. `leaf_size` is the most items in a leaf, 1 by default (the tree as it is); larger values merge small subtrees into one leaf. The boxes are `float32`, and the z of a 2D tree is 0.

## Queries

All queries append to an array you own and never clear it: reset with `results.count = 0` to reuse memory. Results are in no particular order, each handle once.

- `query(*s, shape, *results)` takes a box, sphere, oriented box, capsule, segment or triangle. An item is returned when `overlaps(shape, item box)`, so touching counts and an empty box finds nothing.
- `query_radius(*s, center, radius, *results)` is the sphere case.
- `query_frustum(*bvh, frustum, *results)` returns the items whose boxes may be in view, using `classify`. Like `classify`, it keeps a few items near the frustum's corners that are not visible.
- `raycast(*bvh, ray, callback, data, max_distance)` returns the nearest item as `(handle, distance, found)`. The tree visits boxes the ray meets, nearest first, and calls `callback(handle, ray, limit, data)` for each: return `(distance, true)` when the ray hits the item's real shape within `limit`, or `(0, false)`. Boxes farther than the best hit so far are never passed to the callback.
- `raycast_boxes(*bvh, ray, max_distance)` does the same with the item boxes as the shapes.

Distances count in lengths of `ray.direction`. When several items are hit at one distance, which one is returned is not specified.
