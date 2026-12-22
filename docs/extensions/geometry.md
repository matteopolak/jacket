# Geometry

`Extensions/Geometry` has shapes and the questions games ask about them: ray casts, overlaps, closest points, containment, bounding boxes and view-frustum tests. It builds on [Linear](linear.md) and shares its conventions, and every shape is generic over dimension (2 or 3) and element (`float32` or `float64`).

```jai
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";

main :: () {
    view := look_at_rh(Mat4, Vec3.{ 0, 2, 8 }, Vec3.ZERO, Vec3.Y);
    projection := perspective_rh_zo(Mat4, radians(60.0), 1, 0.1, 100);
    inverse_view_projection, _ := inverse(projection * view);

    ray := ray_from_ndc_zo(inverse_view_projection, Vec2.ZERO);
    hit, ok := raycast(ray, Aabb3.{ Vec3.NEG_ONE, Vec3.ONE });
    print("% % %\n", ok, hit.distance, hit.normal);

    frustum := frustum_zo(Frustum, projection * view);
    print("%\n", classify(frustum, Sphere3.{ Vec3.ZERO, 1 }));
    print("%\n", overlaps(Sphere3.{ .{ 0, 0, 0 }, 1 }, Sphere3.{ .{ 2, 0, 0 }, 1 }));
}
```

```text
true 7.115434 {0, 0, 1}
INSIDE
true
```

The module's header in `stdlib/Extensions/Geometry/module.jai` has a picking example, and every procedure a doc comment with one. To search many shapes, use [Spatial](spatial.md).

## Shapes

| Type | What it is |
| --- | --- |
| `Aabb(N, T)` | axis-aligned box of `min` and `max` corners, empty by default |
| `Sphere(N, T)`, `Circle` | `center` and `radius`, `Circle` being the 2D name |
| `Capsule(N, T)` | a segment `a` to `b` swollen by `radius` |
| `Obb(N, T)` | `center`, `half_extents` and a rotation `axes` |
| `Segment(N, T)`, `Triangle(N, T)` | `a` to `b`; corners `a b c` |
| `Ray(N, T)` | `origin` and a unit `direction` |
| `Plane(N, T)`, `Line2` | `normal` and `offset`, the points where `dot(normal, p) - offset` is zero |
| `Frustum_Of(T)` | six inward-facing planes, `LEFT RIGHT BOTTOM TOP NEAR FAR` |
| `Hit(N, T)` | what a ray cast returns: `distance`, `point`, `normal` |

Names follow Linear (`Aabb2`, `Aabb3`, `DAabb3`, `Sphere3`, `Ray3`, `Frustum`, `DFrustum`), literals build values and `==` compares them.

## Ray casts

`raycast(ray, shape, max_distance)` returns a `Hit` and whether the ray met the shape, for a sphere, box, oriented box, capsule, plane or triangle in 2D or 3D, a 2D segment and a frustum. The normal is a unit vector facing against the ray, and `distance` counts in lengths of `ray.direction`, so it's a distance when that's a unit vector. A ray starting inside a solid hits at distance 0 with a zero normal (`ray_interval` says where it leaves), grazing a box edge or a sphere's rim hits, a 2D triangle is solid whichever way it winds, while a 3D triangle, 2D segment and plane are flat and two-sided, a ray parallel to them missing even when it lies in them. An empty box or negative radius is never hit. Build rays with `ray_through(Ray3, from, to)` or from a screen point with `ray_from_ndc_zo` and `ray_from_ndc_no`, which take the inverse of `projection * view`, NDC y pointing up, so flip `ndc.y` once for Vulkan.

## Overlaps, containment and distances

`overlaps(a, b)` takes most pairs of sphere, box, oriented box, capsule, segment, triangle and plane, in either order, listed in its doc comment, and an unsupported pair fails to compile saying so. Shapes are closed, so touching counts, and ones with a negative size, or the empty box, overlap nothing. Two 3D segments, or a segment and a box, triangle or plane, overlap only when they meet exactly, and `overlaps(a, b, tolerance)` also accepts them within that distance. `contains(shape, point)` tests a sphere, box, oriented box, capsule, 2D triangle or frustum, and `contains(outer, inner)` a box in a box. `closest_point(shape, p)`, `distance_to` and `distance_squared_to` work on a point, `closest_points(a, b)` and `distance_between` on two segments, parallel and zero-length ones included, and `barycentric(triangle, p)` gives the weights and whether `p` is inside, with `from_barycentric` going back.

| Shape | `raycast` | `overlaps` | `contains` | `closest_point` | `bounds` | `classify` |
| --- | --- | --- | --- | --- | --- | --- |
| Sphere, Capsule, Aabb, Obb | 2D, 3D | 2D, 3D | 2D, 3D | 2D, 3D | 2D, 3D | 3D |
| Triangle | 2D, 3D | 2D, 3D | 2D | 2D, 3D | 2D, 3D | 3D |
| Segment | 2D | 2D, 3D | | 2D, 3D | 2D, 3D | 3D |
| Plane | 2D, 3D | 2D, 3D | | 2D, 3D | | |
| Frustum | 3D | 3D | 3D | | 3D | |

A ray meets a 3D segment only by coincidence, so use a thin capsule, flat triangles and planes hold no point, frustums are 3D only and a plane has no box because it's infinite.

## Boxes and frustums

`merge`, `intersection`, `inflate`, `center`, `size`, `half_extents`, `volume`, `surface_area`, `longest_axis` and `corner` work on boxes. `bounds(shape)` wraps a shape, `bounding_aabb(points)` a point set, `bounding_sphere(points)` gives a close but not minimal sphere and `transform(box, matrix)` the box around the transformed one, which grows under rotation, so use an `Obb` to stay tight. The empty box is the default, `is_empty` tests for it and `merge` into it wraps the first point.

`frustum_zo(Frustum, view_projection)` is for depth 0 to 1 (WebGPU, Vulkan, Metal, Direct3D) and `frustum_no` for -1 to 1 (OpenGL), taking any projection Linear builds, reverse-Z and infinite far included, with normalized planes, so `signed_distance` is in world units. `classify(frustum, shape)` returns `.OUTSIDE`, `.INTERSECTING` or `.INSIDE`, never calling a visible shape outside but keeping a few near the corners that aren't visible. `frustum_corners` gives the eight corners and whether they exist (an infinite far plane has none, and `bounds` then reaches infinity), and `fit_orthographic_zo(box, direction, up)`, `fit_orthographic_no` and `fit_frustum(Frustum, box, direction, up)` fit a light looking along `direction` to a box.

## Credits

The closest-point-on-triangle tests follow Christer Ericson's *Real-Time Collision Detection*, the segment-triangle test is Möller-Trumbore and transformed boxes use Arvo's method. See [Third-party material](../third-party.md).
