# Spatial

`Extensions/Spatial` finds the items near a point, inside a box or view or along a ray without testing all of them: a `Grid` for items of similar size that move every frame and a `Bvh` for uneven sizes and ray casts. An item is a handle you choose and an `Aabb` from [Geometry](geometry.md), and both structures work in 2D and 3D with `float32` or `float64`, take an allocator and keep no global state.

```jai
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";

main :: () {
    grid: Grid(2, float32, int);
    init(*grid, 8);
    defer free(*grid);

    insert(*grid, 1, Aabb2.{Vec2.{0, 0}, Vec2.{2, 2}});
    insert(*grid, 2, Aabb2.{Vec2.{40, 0}, Vec2.{42, 2}});

    near: [..] int;
    defer array_free(near);
    query_radius(*grid, Vec2.{1, 1}, 5, *near);
    print("%\n", near);

    move(*grid, 2, Aabb2.{Vec2.{3, 0}, Vec2.{5, 2}});
    near.count = 0;
    query_radius(*grid, Vec2.{1, 1}, 5, *near);
    print("% items near\n", near.count);
}
```

```text
[1]
2 items near
```

The module header is a longer tutorial with a picking example, and every procedure has a doc comment with a runnable one.

| | `Grid(N, T, Handle)` | `Bvh(N, T, Handle)` |
| --- | --- | --- |
| Set of items | `insert` and `delete` | `build`, then `insert` and `delete` |
| Moving an item | `move`, immediately | `move`, immediately |
| Best for | similar-sized items that move: crowds, bullets, particles | level geometry, uneven sizes, ray casts, frustum queries |
| Bounds | none: cells are hashed | none |
| Tuning | `cell_size`: about a typical item | `Bvh_Options`: `bins` |

A handle is any value [Hash_Map](hash-map.md) can key, an integer, pointer, string or struct with equality and hash, unique in its structure: `Grid.insert` returns false for one already present and keeps the first box, and `build` asserts on a duplicate.

## Grid

`init(*grid, cell_size, allocator)` and `free` set it up and release it, and `clear` empties it keeping its memory, cell lists included, so refilling with no more items in no more cells allocates nothing. `insert`, `delete` and `move` return false when the handle is already present (insert) or missing, `contains` and `box_of` look items up and `grid.count` counts them.

## Bvh

`build(*bvh, items, options, allocator)` builds over a slice of `Bvh_Item` with the binned surface area heuristic (`bins = 0` halves at the median, faster to build and a little slower to query), and a `Bvh` never built starts empty. `insert`, `delete` and `move` change the tree at once in about `log n` steps, returning false as the grid's do; insertion hangs the item beside the node it enlarges least and rotates subtrees to keep balance. `cost(*bvh)` is the inner boxes' total surface area, which grows above a fresh tree's after many edits, and `rebuild` restores query speed; when most items move every frame, a `rebuild` per frame or a `Grid` is cheaper than moving them one by one. `contains`, `free` and `bvh.items.count` work as for the grid, `visit_boxes(*bvh, callback, data)` calls `callback(box, leaf, data)` for every box, root first and parents before children, and `export_gpu(*bvh, *nodes, *indices, leaf_size)` writes the tree as flat arrays for a GPU buffer: `Bvh_Gpu_Node`s of 32 bytes (std430-friendly box, `first`, `count`) and `u32` positions in `bvh.items`. A node with `count` 0 is inner with children `first` and `first + 1`, otherwise a leaf of `count` entries of `indices` from `first`; `leaf_size` (1 by default) merges small subtrees into one leaf, boxes are `float32` and a 2D tree's z is 0.

The tree's insertion, sibling choice and rotations follow the dynamic tree of Box2D (erincatto/box2d, MIT license, commit 178495ba), whose license is in `LICENSE-box2d`.

## Queries

Queries append to an array you own without clearing it (set `results.count = 0` to reuse it), give each handle once and in no particular order. `query(*s, shape, *results)` takes a box, sphere, oriented box, capsule, segment or triangle and returns items whose box `overlaps` it, so touching counts and an empty box finds nothing; `query_radius(*s, center, radius, *results)` is the sphere case; and `query_frustum(*bvh, frustum, *results)` returns items whose boxes may be in view using `classify`, which, like it, keeps a few near the frustum's corners that aren't visible. `raycast(*bvh, ray, callback, data, max_distance)` returns the nearest hit as `(handle, distance, found)`, visiting boxes the ray meets nearest first and calling `callback(handle, ray, limit, data)` for each to return `(distance, true)` on a hit of the real shape within `limit` or `(0, false)`, never for a box farther than the best hit, and `raycast_boxes(*bvh, ray, max_distance)` uses the boxes as the shapes. Distances are in lengths of `ray.direction`, and which of several items hit at one distance comes back isn't specified.
