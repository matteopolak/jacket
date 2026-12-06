// Shapes and the questions games ask about them: does this ray hit that box, do these two things
// touch, what is the nearest point, is it inside the camera's view. It builds on `Extensions/Linear`
// and shares its conventions. Every shape is a plain value in 2 or 3 dimensions with `float32` or
// `float64` elements, and every query gives the same result in the interpreter and in compiled code.
// To search many shapes quickly, see `Extensions/Spatial`.
//
// ## The shapes
//
// - [Aabb]: an axis-aligned box, its lowest and highest corner. A new one is the empty box.
// - [Sphere] (a [Circle] in 2D) and [Capsule]: a segment swollen by a radius.
// - [Obb]: a box with any orientation, as a center, half sizes and a rotation.
// - [Segment], [Triangle], and [Ray] (an origin and a unit direction).
// - [Plane] (a [Line2] in 2D): the points where `dot(normal, p) - offset` is zero.
// - [Frustum]: the six planes of a view volume, from [frustum_zo] or [frustum_no].
//
// Names come in the same forms as Linear's: `Aabb3`, `DAabb3` for `float64`, `Aabb2`, and so on.
// Literals build values (`Sphere3.{ center = Vec3.ZERO, radius = 1 }`), and `==` compares them.
//
// ## What you can ask
//
// - [overlaps] for any sensible pair, [contains] for a point, [classify] for a shape against a
//   frustum.
// - [raycast] for a ray against one shape, giving a [Hit] with the distance, the point and the
//   surface normal, or nothing.
// - [closest_point], [distance_to], [closest_points] and [distance_between].
// - Boxes: [merge], [intersection], [inflate], [transform], and [bounds] and [bounding_aabb] to
//   wrap a shape or a set of points.
// - [barycentric] and [from_barycentric] for points on triangles.
// - Frustums: [frustum_corners] and [bounds] for the volume, and [fit_frustum] with
//   [fit_orthographic_zo] and [fit_orthographic_no] to fit a light to a box.
//
// | Shape | [raycast] | [overlaps] | [contains] | [closest_point] | [classify] |
// | --- | --- | --- | --- | --- | --- |
// | Sphere, Capsule, Aabb, Obb | 2D, 3D | 2D, 3D | 2D, 3D | 2D, 3D | 3D |
// | Triangle | 2D, 3D | 2D, 3D | 2D | 2D, 3D | 3D |
// | Segment | 2D | 2D, 3D | | 2D, 3D | 3D |
// | Plane | 2D, 3D | 2D, 3D | | 2D, 3D | |
// | Frustum | 3D | 3D | 3D | | |
//
// ## Conventions
//
// - Right-handed, column vectors and radians, as in Linear. A plane's normal points to its front,
//   and [signed_distance] is positive there. A frustum's planes face inward.
// - Shapes are solid. A ray that starts inside a solid hits it at distance 0 with a zero normal.
//   Planes and triangles are flat: they have a front and a back, and a ray hits either side.
// - Touching counts. Boxes that share a face overlap, and a ray that grazes a box edge hits it.
// - `direction` of a [Ray] must be a unit vector for `distance` to be in world units. [ray_through]
//   and [ray_from_ndc] normalize for you. With a longer direction, distances count in lengths of it.
// - The empty [Aabb] contains nothing and overlaps nothing. Merging into it is how a set of
//   points is wrapped.
//
// ## A worked example: picking
//
// A click picks the nearest thing under the mouse by casting a ray from the camera, first against
// cheap boxes and then against the exact shape. The same camera matrix culls what is out of view.
//
// ```jai
// #import "Extensions/Linear";
// view := look_at_rh(Mat4, Vec3.{ 0, 2, 8 }, Vec3.ZERO, Vec3.Y);
// proj := perspective_rh_zo(Mat4, radians(cast(float) 60.0), 1, 0.1, 100);
// inverse_view_proj, ok := inverse(proj * view);
// assert(ok);
//
// // The middle of the screen is (0, 0) in normalized device coordinates, y up.
// ray := ray_from_ndc_zo(inverse_view_proj, Vec2.ZERO);
//
// // Cheap test first: the model's bounding box.
// model := Triangle3.{ Vec3.{ -2, -2, 0.5 }, Vec3.{ 2, -2, 0.5 }, Vec3.{ 0, 3, 0.5 } };
// box_hit, box_ok := raycast(ray, bounds(model));
// assert(box_ok);
//
// // Then the exact test, and the point and normal for a decal or a selection outline.
// hit, hit_ok := raycast(ray, model);
// assert(hit_ok && hit.distance >= box_hit.distance);
// assert(approx_equal(hit.point.z, 0.5, 1.0e-5) && approx_equal(hit.normal, Vec3.Z, 1.0e-5));
//
// // Culling: only draw what the camera sees.
// frustum := frustum_zo(Frustum, proj * view);
// assert(classify(frustum, bounds(model)) == .INSIDE);
// assert(classify(frustum, Sphere3.{ center = Vec3.{ 0, 0, 50 }, radius = 1 }) == .OUTSIDE);
// ```
//
// ## Pitfalls
//
// - [overlaps] on two 3D segments, or a segment and a box, triangle or plane, is true only when
//   they meet exactly, which rounding rarely allows. Use `overlaps(a, b, tolerance)`, or give the
//   segments a radius as [Capsule]s.
// - [classify] is conservative: `INTERSECTING` can be a shape near a frustum corner that is not
//   visible. It never reports a visible shape as `OUTSIDE`.
// - NDC y points up here. Vulkan's clip space points y down: flip the picked `ndc.y`, or flip the
//   projection, and do it once.
// - A [Hit] normal always faces against the ray, so it is not a triangle's winding normal; use
//   [normal] for that. A ray that starts inside a solid gives a zero normal.
// - A ray parallel to a plane or triangle misses, even when it lies in it.
// - An [Aabb] default-constructed is empty, not a box at the origin. Write `Aabb3.{ min = Vec3.ZERO,
//   max = Vec3.ZERO }` for a point.
// - [transform] gives the box around a transformed box, which is larger than the object when it
//   rotates. Use an [Obb] to keep it tight.
//
// ## Where to look next
//
// `Extensions/Spatial` holds a grid and a bounding volume tree for finding the shapes near a point
// or along a ray among thousands. `Extensions/Linear` builds the cameras and transforms used above.

// test: timeout(120)

// ---- Types ----

// An axis-aligned box in `N` dimensions (2 or 3) with `float32` or `float64` elements, stored as its
// lowest and highest corner. A new one is the empty box: `min` is the largest value and `max` the
// smallest, so merging a point into it gives a box around that point. A box is closed: touching
// boxes overlap. Use the aliases [Aabb2], [Aabb3], [DAabb2] and [DAabb3].
//
// ```jai
// #import "Extensions/Linear";
// box: Aabb3;
// assert(is_empty(box));
// box = merge(box, Vec3.{ 1, 2, 3 });
// box = merge(box, Vec3.{ -1, 0, 5 });
// assert(box.min == Vec3.{ -1, 0, 3 } && box.max == Vec3.{ 1, 2, 5 });
// ```
Aabb :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Aabb", N, T);
} {
    min: Vec(N, T) = #run splat(Vec(N, T), big(T));
    max: Vec(N, T) = #run splat(Vec(N, T), -big(T));

    EMPTY :: Aabb(N, T).{};
}

// `float32` and `float64` boxes in 2 and 3 dimensions.
Aabb2 :: Aabb(2, float32);
// An `Aabb` in 3D with `float32` elements.
Aabb3 :: Aabb(3, float32);
// An `Aabb` in 2D with `float64` elements.
DAabb2 :: Aabb(2, float64);
// An `Aabb` in 3D with `float64` elements.
DAabb3 :: Aabb(3, float64);

// A ball: a disc in 2D and a sphere in 3D. `radius` is at least 0; a radius of 0 is a point. A
// sphere is solid and closed.
//
// ```jai
// #import "Extensions/Linear";
// s := Sphere3.{ center = Vec3.{ 1, 0, 0 }, radius = 2 };
// assert(contains(s, Vec3.{ 3, 0, 0 }) && !contains(s, Vec3.{ 3.1, 0, 0 }));
// ```
Sphere :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Sphere", N, T);
} {
    center: Vec(N, T);
    radius: T;
}

// A disc: a `Sphere` in 2D with `float32` elements.
Sphere2 :: Sphere(2, float32);
// A `Sphere` in 3D with `float32` elements.
Sphere3 :: Sphere(3, float32);
// A `Sphere` in 2D with `float64` elements.
DSphere2 :: Sphere(2, float64);
// A `Sphere` in 3D with `float64` elements.
DSphere3 :: Sphere(3, float64);

// A disc is a [Sphere] in 2D.
Circle :: Sphere2;
// A disc of `float64` elements.
DCircle :: DSphere2;

// A half-line from `origin` along `direction`: the points `origin + direction * t` for `t >= 0`.
// `direction` need not be a unit vector; then `t`, and the `distance` of a [Hit], count in
// lengths of `direction`. A zero direction is a point.
//
// ```jai
// #import "Extensions/Linear";
// r := Ray3.{ origin = Vec3.{ 0, 0, 5 }, direction = Vec3.NEG_Z };
// hit, ok := raycast(r, Aabb3.{ min = Vec3.NEG_ONE, max = Vec3.ONE });
// assert(ok && hit.distance == 4);
// ```
Ray :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Ray", N, T);
} {
    origin: Vec(N, T);
    direction: Vec(N, T);
}

// A `Ray` in 2D with `float32` elements.
Ray2 :: Ray(2, float32);
// A `Ray` in 3D with `float32` elements.
Ray3 :: Ray(3, float32);
// A `Ray` in 2D with `float64` elements.
DRay2 :: Ray(2, float64);
// A `Ray` in 3D with `float64` elements.
DRay3 :: Ray(3, float64);

// The line segment from `a` to `b`. `a == b` is a point.
//
// ```jai
// #import "Extensions/Linear";
// s := Segment3.{ a = Vec3.ZERO, b = Vec3.{ 4, 0, 0 } };
// assert(closest_point(s, Vec3.{ 1, 5, 0 }) == Vec3.{ 1, 0, 0 });
// ```
Segment :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Segment", N, T);
} {
    a: Vec(N, T);
    b: Vec(N, T);
}

// A `Segment` in 2D with `float32` elements.
Segment2 :: Segment(2, float32);
// A `Segment` in 3D with `float32` elements.
Segment3 :: Segment(3, float32);
// A `Segment` in 2D with `float64` elements.
DSegment2 :: Segment(2, float64);
// A `Segment` in 3D with `float64` elements.
DSegment3 :: Segment(3, float64);

// The points `p` with `dot(normal, p) == offset`: a plane in 3D and a line in 2D. `normal` is a unit
// vector and points to the front side; [signed_distance] is positive there. The constructors
// [from_point_normal], [plane_through] and [line_through] build one with a unit normal.
//
// ```jai
// #import "Extensions/Linear";
// ground := from_point_normal(Plane3, Vec3.{ 0, 1, 0 }, Vec3.Y);
// assert(signed_distance(ground, Vec3.{ 5, 3, 5 }) == 2 && ground.offset == 1);
// ```
Plane :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Plane", N, T);
} {
    normal: Vec(N, T);
    offset: T;
}

// A line: a `Plane` in 2D with `float32` elements.
Plane2 :: Plane(2, float32);
// A `Plane` in 3D with `float32` elements.
Plane3 :: Plane(3, float32);
// A line: a `Plane` in 2D with `float64` elements.
DPlane2 :: Plane(2, float64);
// A `Plane` in 3D with `float64` elements.
DPlane3 :: Plane(3, float64);

// A plane in 2D is a line.
Line2 :: Plane2;
// A line of `float64` elements.
DLine2 :: DPlane2;

// A triangle with corners `a`, `b`, `c`: a solid region in 2D and a flat one in 3D. Corners in
// counterclockwise order face the viewer; [normal] follows the right-hand rule. A triangle whose
// corners are collinear is degenerate and the queries say what they do with it.
//
// ```jai
// #import "Extensions/Linear";
// t := Triangle3.{ a = Vec3.ZERO, b = Vec3.X, c = Vec3.Y };
// assert(normal(t) == Vec3.Z && area(t) == 0.5);
// ```
Triangle :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Triangle", N, T);
} {
    a: Vec(N, T);
    b: Vec(N, T);
    c: Vec(N, T);
}

// A `Triangle` in 2D with `float32` elements.
Triangle2 :: Triangle(2, float32);
// A `Triangle` in 3D with `float32` elements.
Triangle3 :: Triangle(3, float32);
// A `Triangle` in 2D with `float64` elements.
DTriangle2 :: Triangle(2, float64);
// A `Triangle` in 3D with `float64` elements.
DTriangle3 :: Triangle(3, float64);

// The points within `radius` of the segment from `a` to `b`: a pill shape, good for characters.
// It is solid and closed. A radius of 0 is the segment itself.
//
// ```jai
// #import "Extensions/Linear";
// c := Capsule3.{ a = Vec3.ZERO, b = Vec3.{ 0, 2, 0 }, radius = 0.5 };
// assert(contains(c, Vec3.{ 0.4, 2.3, 0 }) && !contains(c, Vec3.{ 0.4, 2.4, 0 }));
// ```
Capsule :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Capsule", N, T);
} {
    a: Vec(N, T);
    b: Vec(N, T);
    radius: T;
}

// A `Capsule` in 2D with `float32` elements.
Capsule2 :: Capsule(2, float32);
// A `Capsule` in 3D with `float32` elements.
Capsule3 :: Capsule(3, float32);
// A `Capsule` in 2D with `float64` elements.
DCapsule2 :: Capsule(2, float64);
// A `Capsule` in 3D with `float64` elements.
DCapsule3 :: Capsule(3, float64);

// An oriented box: a box of half sizes `half_extents` along the columns of `axes`, centered on
// `center`. `axes` is a rotation matrix (orthonormal columns) and is the identity for a new box, so
// it starts out axis aligned. A box is closed and solid.
//
// ```jai
// #import "Extensions/Linear";
// turn := rotation_z(Mat3, radians(cast(float) 90.0));
// box := Obb3.{ center = Vec3.ZERO, half_extents = Vec3.{ 2, 1, 1 }, axes = turn };
// assert(contains(box, Vec3.{ 0, 1.9, 0 }) && !contains(box, Vec3.{ 1.9, 0, 0 }));
// ```
Obb :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Obb", N, T);
} {
    center: Vec(N, T);
    half_extents: Vec(N, T);
    axes: Mat(N, T);
}

// An `Obb` in 2D with `float32` elements.
Obb2 :: Obb(2, float32);
// An `Obb` in 3D with `float32` elements.
Obb3 :: Obb(3, float32);
// An `Obb` in 2D with `float64` elements.
DObb2 :: Obb(2, float64);
// An `Obb` in 3D with `float64` elements.
DObb3 :: Obb(3, float64);

// The six planes of a view volume, all with normals pointing inside, so a point is inside when
// [signed_distance] is at least 0 for every plane. Build one from a view-projection matrix with
// [frustum_zo] or [frustum_no]. `planes` are in the order `Frustum.LEFT`, `RIGHT`, `BOTTOM`,
// `TOP`, `NEAR`, `FAR`.
//
// ```jai
// #import "Extensions/Linear";
// proj := perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 10);
// f := frustum_zo(Frustum, proj);
// assert(contains(f, Vec3.{ 0, 0, -5 }) && !contains(f, Vec3.{ 0, 0, 5 }));
// ```
Frustum_Of :: struct(T: Type) #modify {
    return shape_parameters_valid("Frustum", 3, T);
} {
    planes: [6] Plane(3, T);

    LEFT :: 0;
    RIGHT :: 1;
    BOTTOM :: 2;
    TOP :: 3;
    NEAR :: 4;
    FAR :: 5;
}

// A `Frustum_Of` `float32` elements.
Frustum :: Frustum_Of(float32);
// A `Frustum_Of` `float64` elements.
DFrustum :: Frustum_Of(float64);

// Where a ray first touched a shape: `distance` along the ray (in lengths of the ray's
// direction), the `point` and the surface `normal` there, which faces against the ray. When the
// ray starts inside a solid shape the hit is at distance 0 with `point` the origin and a zero
// `normal`.
//
// ```jai
// #import "Extensions/Linear";
// r := Ray3.{ origin = Vec3.{ -3, 0, 0 }, direction = Vec3.X };
// hit, ok := raycast(r, Sphere3.{ center = Vec3.ZERO, radius = 1 });
// assert(ok && hit.distance == 2 && hit.point == Vec3.{ -1, 0, 0 } && hit.normal == Vec3.NEG_X);
// ```
Hit :: struct(N: int, T: Type) #modify {
    return shape_parameters_valid("Hit", N, T);
} {
    distance: T;
    point: Vec(N, T);
    normal: Vec(N, T);
}

// A `Hit` in 2D with `float32` elements.
Hit2 :: Hit(2, float32);
// A `Hit` in 3D with `float32` elements.
Hit3 :: Hit(3, float32);
// A `Hit` in 2D with `float64` elements.
DHit2 :: Hit(2, float64);
// A `Hit` in 3D with `float64` elements.
DHit3 :: Hit(3, float64);

// How a shape lies against a view volume, from [classify]: wholly outside, crossing a boundary, or
// wholly inside.
Containment :: enum u8 {
    OUTSIDE;
    INTERSECTING;
    INSIDE;
}

#load "support.jai";
#load "operators.jai";
#load "aabb.jai";
#load "shapes.jai";
#load "query.jai";
#load "overlap.jai";
#load "raycast.jai";
#load "frustum.jai";
