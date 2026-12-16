# Geometry

`#import "Extensions/Geometry"` provides shapes and the queries games ask about them: ray casts, overlaps, closest points, containment, bounding boxes and view-frustum tests. It builds on [Linear](linear.md) and shares its conventions: right-handed, column vectors and radians. Every shape is generic over its dimension (2 or 3) and element type (`float32` or `float64`).

```jai
#import "Extensions/Linear";
#import "Extensions/Geometry";

view := look_at_rh(Mat4, Vec3.{0, 2, 8}, Vec3.ZERO, Vec3.Y);
proj := perspective_rh_zo(Mat4, radians(60.0), 1, 0.1, 100);
inverse_view_proj, _ := inverse(proj * view);

ray := ray_from_ndc_zo(inverse_view_proj, Vec2.ZERO);
hit, ok := raycast(ray, Aabb3.{Vec3.NEG_ONE, Vec3.ONE});
frustum := frustum_zo(Frustum, proj * view);
visible := classify(frustum, Sphere3.{Vec3.ZERO, 1}) != .OUTSIDE;
```

The module header in `stdlib/Extensions/Geometry/module.jai` is a longer tutorial with a picking example, and every procedure has a doc comment with a runnable example. To search many shapes, use [Spatial](spatial.md).

## Shapes

| Type | What it is |
| --- | --- |
| `Aabb(N, T)` | axis-aligned box: `min` and `max` corners. A new one is empty |
| `Sphere(N, T)`, `Circle` | `center` and `radius`; `Circle` is the 2D name |
| `Capsule(N, T)` | a segment `a` to `b` swollen by `radius` |
| `Obb(N, T)` | oriented box: `center`, `half_extents` and a rotation `axes` |
| `Segment(N, T)` | `a` to `b` |
| `Triangle(N, T)` | corners `a b c` |
| `Ray(N, T)` | `origin` and a unit `direction` |
| `Plane(N, T)`, `Line2` | `normal` and `offset`: the points where `dot(normal, p) - offset` is zero. `Line2` is the 2D name |
| `Frustum_Of(T)` | six inward-facing planes: `LEFT RIGHT BOTTOM TOP NEAR FAR` |
| `Hit(N, T)` | the result of a ray cast: `distance`, `point` and `normal` |

Aliases follow Linear: `Aabb2`, `Aabb3`, `DAabb3` for `float64`, `Sphere3`, `Ray3`, `Frustum`, `DFrustum` and so on. Literals build values and `==` compares them.

## Ray casts

`raycast(ray, shape, max_distance)` returns a `Hit` and whether the ray met the shape. It takes a sphere, box, oriented box, capsule, plane or triangle in 2D or 3D, a 2D segment and a frustum.

- The normal is a unit vector that faces against the ray.
- `distance` counts in lengths of `ray.direction`. It is a distance when the direction is a unit vector.
- A ray that starts inside a solid hits at distance 0 with a zero normal. `ray_interval` gives where it leaves.
- Grazing a box edge or a sphere's rim hits.
- A 2D triangle is a solid region whichever way its corners run. A 3D triangle, a 2D segment and a plane are flat and two-sided.
- A ray parallel to a plane, a 3D triangle or a 2D segment misses, even when it lies in it.
- An empty box or a negative radius is never hit.

Build rays with `ray_through(Ray3, from, to)`, or from a screen point with `ray_from_ndc_zo` and `ray_from_ndc_no`, which take the inverse of `projection * view`. NDC y points up. Vulkan's clip space points y down: flip `ndc.y` once.

## Overlaps and containment

`overlaps(a, b)` takes most pairs of sphere, box, oriented box, capsule, segment, triangle and plane, in either order. The doc comment on `overlaps` lists the pairs; an unsupported pair fails to compile with a message that says so.

- Shapes are closed: touching counts.
- Two 3D segments, or a segment and a box, triangle or plane, overlap only when they meet exactly. `overlaps(a, b, tolerance)` is true when the shapes overlap or are at most `tolerance` apart.
- A shape with a negative size overlaps nothing, and the empty box overlaps nothing.

`contains(shape, point)` tests a point against a sphere, box, oriented box, capsule, 2D triangle or frustum, and `contains(outer_box, inner_box)` tests a box.

## What each query takes

`2D` and `3D` mark the dimensions a query accepts. A shape with no mark is not taken.

| Shape | `raycast` | `overlaps` | `contains` a point | `closest_point` | `bounds` | `classify` |
| --- | --- | --- | --- | --- | --- | --- |
| Sphere, Capsule, Aabb, Obb | 2D, 3D | 2D, 3D | 2D, 3D | 2D, 3D | 2D, 3D | 3D |
| Triangle | 2D, 3D | 2D, 3D | 2D | 2D, 3D | 2D, 3D | 3D |
| Segment | 2D | 2D, 3D | | 2D, 3D | 2D, 3D | 3D |
| Plane | 2D, 3D | 2D, 3D | | 2D, 3D | | |
| Frustum | 3D | 3D | 3D | | 3D | |

Why the gaps are there: a ray meets a 3D segment only by coincidence, so use a thin capsule. A 3D triangle and a plane are flat and hold no point. A frustum exists in 3D only, and a plane is the infinite case of everything, so it has no box.

## Distances

- `closest_point(shape, p)` and `distance_to(shape, p)`, with `distance_squared_to` to skip the square root.
- `closest_points(a, b)` and `distance_between(a, b)` for two segments, including parallel and zero-length ones.
- `barycentric(triangle, p)` gives the weights of `a b c` and whether `p` lies inside, and `from_barycentric` goes back.

## Boxes

- `merge`, `intersection`, `inflate`, `center`, `size`, `half_extents`, `volume`, `surface_area`, `longest_axis` and `corner`.
- `bounds(shape)` wraps a sphere, oriented box, capsule, segment, triangle or box, and `bounding_aabb(points)` wraps a point set. `bounding_sphere(points)` is a close, not minimal, sphere.
- `transform(box, matrix)` gives the box around the transformed box, which grows when it rotates. Use an `Obb` to stay tight.
- The empty box is the default. `is_empty` tests for it and `merge` into it gives a box around the first point.

## View frustums

`frustum_zo(Frustum, view_proj)` is for depth 0 to 1 (WebGPU, Vulkan, Metal, Direct3D) and `frustum_no` for depth -1 to 1 (OpenGL). Planes are normalized, so `signed_distance` to one is in world units. A reverse-Z or infinite-far projection works as it is.

`classify(frustum, shape)` returns `.OUTSIDE`, `.INTERSECTING` or `.INSIDE` for a sphere, box, oriented box, capsule, segment or triangle. It never reports a visible shape as outside, and keeps a few shapes near the frustum's corners that are not visible.

- `frustum_corners(frustum)` gives the eight corners and whether they exist. A frustum with an infinite far plane has none, and `bounds(frustum)` then reaches infinity.
- `fit_orthographic_zo(box, direction, up)` and `fit_orthographic_no` build the view-projection of a light looking along `direction` that just holds `box`, for depth 0 to 1 and -1 to 1. `fit_frustum(Frustum, box, direction, up)` gives its frustum.
- `frustum_zo` and `frustum_no` take every projection Linear builds: perspective and orthographic, right- and left-handed, finite and infinite reverse-Z.

## Tests

The module is checked against independent formulations on random shapes (ray casts against face planes, overlaps against distances, distances against searches), against hand-written edge cases, and against expected values from `tools/stdlib_conformance/geometry.py` (run by `jacket test` into `target/geometry-conformance/`), which computes ray, box, sphere and segment cases in exact fractions.

`tests/threejs.jai` is a translation of three.js's Ray, Box3, Sphere, Plane, Triangle and Frustum unit tests (MIT license, kept in `tests/three.js-LICENSE`). The file header names the commit and how each three.js convention maps to this module's. Plane offsets have the opposite sign.

## Credits

The closest-point-on-triangle tests follow Christer Ericson's *Real-Time Collision Detection*, the segment-triangle test is Moller-Trumbore, and transformed boxes use Arvo's method. See [Third-party material](../third-party.md) for every credit in the repository.
