# Changing Spatial

Notes for changing the code behind [Spatial](../../../extensions/spatial.md).

## Tests

Property tests compare every query with a scan over all items, on random scenes in 2D and 3D, after inserts, moves and deletes, with large and tiny cells, and with the tree after random sequences of inserts, deletes and moves. Each step of those sequences checks the tree's links, heights and boxes, and the tree must stay shallow and within a small factor of a fresh build's `cost`. Ray casts are compared with the nearest hit found by testing every item, and frustum queries with `classify` on every box. Other tests compare both structures with answers worked out in Python in exact fractions (`tools/conformance/stdlib/spatial.py`, which `jacket test` runs): area, ball, segment, triangle, ray and frustum queries on seeded 2D and 3D scenes with degenerate boxes, boxes on cell boundaries, far and negative coordinates and identical boxes, for several cell sizes, tree layouts and insert orders, and the answers after each step of random insert, delete and move sequences. Hand-written tests cover the edge cases above, the cost of small trees, which allocator each structure uses, that a cleared grid refills with no allocations (a counting allocator), and that the arrays of `export_gpu` bound leaf sizes and give the same items as `query` when walked on the CPU.
