// Equality of shapes: two shapes are equal when every field is equal. Rounding is not forgiven; compare
// with a tolerance by comparing the fields.

// Whether two boxes have the same corners. Every empty box made by `Aabb.EMPTY` equals it, but a box
// that was emptied by [intersection] may differ.
//
// ```jai
// #import "Extensions/Linear";
// assert(Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE } == Aabb3.{ min = Vec3.ZERO, max = Vec3.ONE });
// assert(Aabb3.EMPTY == Aabb3.{});
// ```
operator == :: inline (a: $A/Aabb, b: A) -> bool {
    return a.min == b.min && a.max == b.max;
}

// Whether two spheres have the same center and radius.
//
// ```jai
// #import "Extensions/Linear";
// assert(Sphere2.{ center = Vec2.X, radius = 2 } == Sphere2.{ center = Vec2.X, radius = 2 });
// ```
operator == :: inline (a: $S/Sphere, b: S) -> bool {
    return a.center == b.center && a.radius == b.radius;
}

// Whether two rays have the same origin and direction.
//
// ```jai
// #import "Extensions/Linear";
// assert(Ray3.{ origin = Vec3.ZERO, direction = Vec3.X } == Ray3.{ origin = Vec3.ZERO, direction = Vec3.X });
// ```
operator == :: inline (a: $R/Ray, b: R) -> bool {
    return a.origin == b.origin && a.direction == b.direction;
}

// Whether two segments have the same endpoints in the same order.
//
// ```jai
// #import "Extensions/Linear";
// assert(Segment3.{ a = Vec3.ZERO, b = Vec3.X } == Segment3.{ a = Vec3.ZERO, b = Vec3.X });
// ```
operator == :: inline (a: $S/Segment, b: S) -> bool {
    return a.a == b.a && a.b == b.b;
}

// Whether two planes have the same normal and offset.
//
// ```jai
// #import "Extensions/Linear";
// assert(from_point_normal(Plane3, Vec3.Y, Vec3.Y) == Plane3.{ normal = Vec3.Y, offset = 1 });
// ```
operator == :: inline (a: $P/Plane, b: P) -> bool {
    return a.normal == b.normal && a.offset == b.offset;
}

// Whether two triangles have the same corners in the same order.
//
// ```jai
// #import "Extensions/Linear";
// t := Triangle2.{ a = Vec2.ZERO, b = Vec2.X, c = Vec2.Y };
// assert(t == Triangle2.{ a = Vec2.ZERO, b = Vec2.X, c = Vec2.Y });
// ```
operator == :: inline (a: $T/Triangle, b: T) -> bool {
    return a.a == b.a && a.b == b.b && a.c == b.c;
}

// Whether two capsules have the same endpoints and radius.
//
// ```jai
// #import "Extensions/Linear";
// c := Capsule3.{ a = Vec3.ZERO, b = Vec3.Y, radius = 1 };
// assert(c == Capsule3.{ a = Vec3.ZERO, b = Vec3.Y, radius = 1 });
// ```
operator == :: inline (a: $C/Capsule, b: C) -> bool {
    return a.a == b.a && a.b == b.b && a.radius == b.radius;
}

// Whether two oriented boxes have the same center, half sizes and axes.
//
// ```jai
// #import "Extensions/Linear";
// o := Obb3.{ center = Vec3.X, half_extents = Vec3.ONE };
// assert(o == Obb3.{ center = Vec3.X, half_extents = Vec3.ONE });
// ```
operator == :: inline (a: $O/Obb, b: O) -> bool {
    return a.center == b.center && a.half_extents == b.half_extents && a.axes == b.axes;
}

// Whether two frustums have the same six planes.
//
// ```jai
// #import "Extensions/Linear";
// proj := perspective_rh_zo(Mat4, radians(cast(float) 90.0), 1, 1, 10);
// assert(frustum_zo(Frustum, proj) == frustum_zo(Frustum, proj));
// ```
operator == :: inline (a: $F/Frustum_Of, b: F) -> bool {
    for i: 0..5 {
        if a.planes[i] != b.planes[i] return false;
    }

    return true;
}

// Whether two hits have the same distance, point and normal.
//
// ```jai
// #import "Extensions/Linear";
// h := Hit3.{ distance = 1, point = Vec3.X, normal = Vec3.NEG_X };
// assert(h == Hit3.{ distance = 1, point = Vec3.X, normal = Vec3.NEG_X });
// ```
operator == :: inline (a: $H/Hit, b: H) -> bool {
    return a.distance == b.distance && a.point == b.point && a.normal == b.normal;
}
