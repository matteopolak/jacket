# Spatial

`#import "Extensions/Spatial"` finds the items near a point, inside a box or view, or along a ray without testing all of them. A `Grid` handles items of similar size that move every frame, and a `Bvh` handles uneven sizes and answers ray casts. Items are a handle you choose plus an `Aabb` from [Geometry](geometry.md). Both structures work in 2D and 3D with `float32` or `float64`, take an allocator, and keep no global state.

```jai
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";

grid: Grid(2, float32, int);
init(*grid, 8);
defer deinit(*grid);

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

- `init(*grid, cell_size, allocator)` and `deinit`. `clear` empties it and keeps its memory.
- `insert`, `delete` and `move` return false when the handle is already present (insert) or missing (the others).
- `contains` and `box_of` look an item up by handle. `grid.count` is the number of items.

## Bvh

The tree's insertion, sibling choice and rotations follow the dynamic tree of Box2D (erincatto/box2d, MIT license, commit 178495ba); `LICENSE-box2d` holds its license.

- `build(*bvh, items, options, allocator)` builds over a slice of `Bvh_Item`. It builds with the binned surface area heuristic; `bins = 0` halves at the median instead, which builds faster and queries a little slower. A `Bvh` that was never built starts empty.
- `insert`, `delete` and `move` change the tree at once, each in about `log n` steps, and return false when the handle is already present (insert) or missing (the others). Insertion hangs the item beside the node it enlarges least and rotates subtrees to keep the tree balanced, as in Box2D's dynamic tree (MIT).
- `cost(*bvh)` is the total surface area of the inner boxes. After many edits it grows above a fresh tree's cost over the same items; `rebuild` builds again over the current boxes and restores query speed. When most items move every frame, `rebuild` per frame or a `Grid` is cheaper than moving them one by one.
- `contains` and `deinit` as for the grid. `bvh.items.count` is the number of items.

## Queries

All queries append to an array you own and never clear it: reset with `results.count = 0` to reuse memory. Results are in no particular order, each handle once.

- `query(*s, shape, *results)` takes a box, sphere, oriented box, capsule, segment or triangle. An item is returned when `overlaps(shape, item box)`, so touching counts and an empty box finds nothing.
- `query_radius(*s, center, radius, *results)` is the sphere case.
- `query_frustum(*bvh, frustum, *results)` returns the items whose boxes may be in view, using `classify`. Like `classify`, it keeps a few items near the frustum's corners that are not visible.
- `raycast(*bvh, ray, callback, data, max_distance)` returns the nearest item as `(handle, distance, found)`. The tree visits boxes the ray meets, nearest first, and calls `callback(handle, ray, limit, data)` for each: return `(distance, true)` when the ray hits the item's real shape within `limit`, or `(0, false)`. Boxes farther than the best hit so far are never passed to the callback.
- `raycast_boxes(*bvh, ray, max_distance)` does the same with the item boxes as the shapes.

Distances count in lengths of `ray.direction`. When several items are hit at one distance, which one is returned is not specified.

## Tests

Property tests compare every query with a scan over all items, on random scenes in 2D and 3D, after inserts, moves and deletes, with large and tiny cells, and with the tree after random sequences of inserts, deletes and moves. Each step of those sequences checks the tree's links, heights and boxes, and the tree must stay shallow and within a small factor of a fresh build's `cost`. Ray casts are compared with the nearest hit found by testing every item, and frustum queries with `classify` on every box. Other tests compare both structures with answers worked out in Python in exact fractions (`tools/stdlib_conformance/spatial.py`, which `jacket test` runs): area, ball, segment, triangle, ray and frustum queries on seeded 2D and 3D scenes with degenerate boxes, boxes on cell boundaries, far and negative coordinates and identical boxes, for several cell sizes, tree layouts and insert orders, and the answers after each step of random insert, delete and move sequences. Hand-written tests cover the edge cases above, the cost of small trees, and which allocator each structure uses.
