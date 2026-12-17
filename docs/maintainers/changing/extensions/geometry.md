# Changing Geometry

Notes for changing the code behind [Geometry](../../../extensions/geometry.md).

## Tests

The module is checked against independent formulations on random shapes (ray casts against face planes, overlaps against distances, distances against searches), against hand-written edge cases, and against expected values from `tools/stdlib_conformance/geometry.py` (run by `jacket test` into `target/geometry-conformance/`), which computes ray, box, sphere and segment cases in exact fractions.

`tests/threejs.jai` is a translation of three.js's Ray, Box3, Sphere, Plane, Triangle and Frustum unit tests (MIT license, kept in `tests/three.js-LICENSE`). The file header names the commit and how each three.js convention maps to this module's. Plane offsets have the opposite sign.
