#import "Basic";
// A plane from its coefficients, for the plane `a*x + b*y + c*z + d = 0`.
//
// - a: the normal's x.
// - b: the normal's y.
// - c: the normal's z.
// - d: the offset.

// Builds a `Plane3` from four coefficients `a, b, c, d`, a `Vector4`, a normal and a `d`, or a normal and a point on the plane (then `d = -dot(normal, point)`). The normal is stored as given; it is not normalized.
//
// ```jai
// p := make_plane(xyz(0, 0, 1), xyz(0, 0, 3)); // the plane z = 3
// assert(p.d == -3);
// assert(make_plane(1, 2, 3, 4).d == 4 && make_plane(xyz(1, 2, 3), 4).normal == xyz(1, 2, 3));
// ```
// Sources: [@byteron/zeon, src/main.jai:207]
make_plane :: (a: float, b: float, c: float, d: float) -> Plane3 {
    return .{ a, b, c, d };
}

// A plane from a normal and an offset.
//
// - v: the normal.
// - d: the offset, added after the dot product with the normal.

// Builds a `Plane3` from four coefficients `a, b, c, d`, a `Vector4`, a normal and a `d`, or a normal and a point on the plane (then `d = -dot(normal, point)`). The normal is stored as given; it is not normalized.
//
// ```jai
// p := make_plane(xyz(0, 0, 1), xyz(0, 0, 3)); // the plane z = 3
// assert(p.d == -3);
// assert(make_plane(1, 2, 3, 4).d == 4 && make_plane(xyz(1, 2, 3), 4).normal == xyz(1, 2, 3));
// ```
// Sources: [@byteron/zeon, src/main.jai:207]
make_plane :: (v: Vector3, d: float) -> Plane3 {
    return .{ v.x, v.y, v.z, d };
}

// A plane with the given normal that passes through a point.
//
// - v: the normal.
// - x: a point on the plane.

// Builds a `Plane3` from four coefficients `a, b, c, d`, a `Vector4`, a normal and a `d`, or a normal and a point on the plane (then `d = -dot(normal, point)`). The normal is stored as given; it is not normalized.
//
// ```jai
// p := make_plane(xyz(0, 0, 1), xyz(0, 0, 3)); // the plane z = 3
// assert(p.d == -3);
// assert(make_plane(1, 2, 3, 4).d == 4 && make_plane(xyz(1, 2, 3), 4).normal == xyz(1, 2, 3));
// ```
// Sources: [@byteron/zeon, src/main.jai:207]
make_plane :: (v: Vector3, x: Vector3) -> Plane3 {
    return make_plane(v, -dot(v, x));
}

// A plane through a point with the given normal.
//
// - point: a point on the plane.
// - normal: the plane's normal.

// A plane through `point` with the given `normal`: `make_plane(normal, point)`.
//
// ```jai
// p := plane_from_point_and_normal(xyz(0, 5, 0), xyz(0, 1, 0));
// assert(plane_dot(p, xyz(7, 8, 7)) == 3);
// ```
// Sources: [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 0:00:48], [@jblow-stream-2025-12-14-late-night-bugfixation, 0:17:20], [@jblow-stream-2025-04-06-delivering-value-playtesters, 2:19:16]
plane_from_point_and_normal :: (point: Vector3, normal: Vector3) -> Plane3 {
    return make_plane(normal, point);
}

// A plane from a vector holding the normal in x, y, z and the offset in w.
//
// - v: the normal in x, y, z and the offset in w.

// Builds a `Plane3` from four coefficients `a, b, c, d`, a `Vector4`, a normal and a `d`, or a normal and a point on the plane (then `d = -dot(normal, point)`). The normal is stored as given; it is not normalized.
//
// ```jai
// p := make_plane(xyz(0, 0, 1), xyz(0, 0, 3)); // the plane z = 3
// assert(p.d == -3);
// assert(make_plane(1, 2, 3, 4).d == 4 && make_plane(xyz(1, 2, 3), 4).normal == xyz(1, 2, 3));
// ```
// Sources: [@byteron/zeon, src/main.jai:207]
make_plane :: (v: Vector4) -> Plane3 {
    return .{ v.x, v.y, v.z, v.w };
}

// The plane's normal.
//
// - p: the plane.

// The `(a, b, c)` normal of a plane (the same as its `normal` field).
//
// ```jai
// p := make_plane(xyz(0, 1, 0), xyz(0, 2, 0));
// assert(get_normal(p) == xyz(0, 1, 0));
// ```
// Sources: [@kujukuju/kodapathfinding, nav_mesh_editor.jai:1129], [@kujukuju/kodaphysics, src/World.jai:295], [@byteron/zeon, src/editor.jai:343]
get_normal :: (p: Plane3) -> Vector3 {
    return p.normal;
}

// Scales a vector or quaternion to length 1. Given a pointer it normalizes in place and returns the length it had; given a value it returns the normalized copy.
//
// If the length is not above `epsilon` (default 0, so only an exactly zero length), the vector is not scaled: it is replaced by `fallback` (default all zeros). The comparison is against the rounded `float` length. Components are scaled at `float64` precision, so tiny and huge vectors keep their direction. A `Plane3` is normalized by its normal's length, so the normal is unit length and the plane stays the same plane.
//
// ```jai
// v := xyz(0, 3, 4);
// n := normalize(*v);
// assert(n == 5 && v == xyz(0, 0.6, 0.8));
// assert(normalize(xy(0, 2)) == xy(0, 1));
// w := xy(0, 0);
// normalize(*w, fallback = xy(1, 0));
// assert(w == xy(1, 0));
// ```
// Sources: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 1:02:03], [@jblow-stream-2023-12-18-game-n-compiler, 2:33:56], [@4iwen/raytracing, main.jai:23]
normalize :: (p: Plane3) -> Plane3 {
    n := length(p.normal);
    if n == 0 return p;
    return .{ p.a / n, p.b / n, p.c / n, p.d / n };
} @UseResult

// The plane through three points, with a unit normal.
// The normal follows the winding of `p0`, `p1`, `p2`.
//
// - p0: the first point.
// - p1: the second point.
// - p2: the third point.

// The plane through three points, with a unit normal `cross(p1 - p0, p2 - p0)`: the normal points towards the side from which `p0, p1, p2` appear counter-clockwise. Collinear points give a zero normal.
//
// ```jai
// p := normalized_plane_from_points(xyz(0, 0, 0), xyz(1, 0, 0), xyz(0, 1, 0));
// assert(p.normal == xyz(0, 0, 1) && p.d == 0);
// ```
// Sources: [@byteron/zeon, modules/Engine/camera.jai:107]
normalized_plane_from_points :: (p0: Vector3, p1: Vector3, p2: Vector3) -> Plane3 {
    return make_plane(unit_vector(cross(p1 - p0, p2 - p0)), p0);
}

// The signed distance from a point to the plane, if the normal has unit length.
// Positive on the side the normal faces.
//
// - plane: the plane.
// - v: the point.

// `dot(plane.normal, v) + plane.d`: the signed distance from point `v` to the plane if the normal has unit length (positive on the side of the normal, zero on the plane), otherwise that distance times the normal's length. The procedure is `#symmetric`, so the point may come first.
//
// ```jai
// p := make_plane(xyz(0, 1, 0), xyz(0, 2, 0));
// assert(plane_dot(p, xyz(0, 5, 0)) == 3 && plane_dot(p, xyz(0, 0, 0)) == -2);
// assert(plane_dot(xyz(0, 5, 0), p) == 3);
// ```
// Sources: [@irvingwash/metal, modules/More_Math/module.jai:287], [@byteron/zeon, modules/Engine/math.jai:138], [@evocn/eon, source/experiments/frustum.jai:31]
plane_dot :: (plane: Plane3, v: Vector3) -> float #symmetric {
    return dot(plane.normal, v) + plane.d;
}

// A struct printer for matrices. Prints each row on its own line. Returns false for any other type.
//
// - builder: where the text is appended.
// - any: the value being printed.
// - user_data: unused.

// A struct printer that prints a `Matrix2`, `Matrix3`, `Matrix4` or `Matrix4x3` as one row per line, each row as `(a, b, c)` with six decimal places and followed by a newline. Returns false for any other type. See `math_struct_printer` for how to install it.
//
// ```jai
// context.print_style.struct_printer = math_struct_printer;
// text := tprint("%", Matrix2_Identity);
// assert(text == "(1.000000, 0.000000)\n(0.000000, 1.000000)\n");
// ```
// Sources: [@michaelsmiller/jai-chem, src/main.jai:57]
print_matrix :: (builder: *String_Builder, any: Any, user_data: *void) -> bool {
    if any.type == type_info(Matrix2) {
        m := cast(*Matrix2) any.value_pointer;
        for r: m.v {
            print_components(builder, r.component);
            append(builder, "\n");
        }

        return true;
    }

    if any.type == type_info(Matrix3) {
        m := cast(*Matrix3) any.value_pointer;
        for r: m.v {
            print_components(builder, r.component);
            append(builder, "\n");
        }

        return true;
    }

    if any.type == type_info(Matrix4) {
        m := cast(*Matrix4) any.value_pointer;
        for r: m.v {
            print_components(builder, r.component);
            append(builder, "\n");
        }

        return true;
    }

    if any.type == type_info(Matrix4x3) {
        m := cast(*Matrix4x3) any.value_pointer;
        for r: m.v {
            print_components(builder, r.component);
            append(builder, "\n");
        }

        return true;
    }

    return false;
}

// A struct printer for the math types: matrices, vectors, quaternions and planes.
// Returns false for any other type.
//
// - builder: where the text is appended.
// - any: the value being printed.
// - user_data: unused.

// A struct printer for the types of this module: a vector or quaternion prints as `(x, y, z)`, a plane as its four coefficients and a matrix one row per line (via `print_matrix`), every number with six decimal places. It returns false for any other type, so the default formatting applies. Install it with `context.print_style.struct_printer = math_struct_printer;` to make `print("%", v)` use it.
//
// ```jai
// #import "Basic";
// context.print_style.struct_printer = math_struct_printer;
// text := tprint("%", xyz(1, 2, 3.5));
// assert(text == "(1.000000, 2.000000, 3.500000)");
// assert(tprint("%", Quaternion.{}) == "(0.000000, 0.000000, 0.000000, 1.000000)");
// ```
// Sources: [@nick-celestin-zizic/rodoslov, main.jai:244]
math_struct_printer :: (builder: *String_Builder, any: Any, user_data: *void) -> bool {
    if print_matrix(builder, any, user_data) return true;

    if any.type == type_info(Vector2) {
        v := cast(*Vector2) any.value_pointer;
        print_components(builder, v.component);
        return true;
    }

    if any.type == type_info(Vector3) {
        v := cast(*Vector3) any.value_pointer;
        print_components(builder, v.component);
        return true;
    }

    if any.type == type_info(Vector4) {
        v := cast(*Vector4) any.value_pointer;
        print_components(builder, v.component);
        return true;
    }

    if any.type == type_info(Quaternion) {
        v := cast(*Quaternion) any.value_pointer;
        print_components(builder, v.component);
        return true;
    }

    if any.type == type_info(Plane3) {
        v := cast(*Plane3) any.value_pointer;
        print_components(builder, v.vector4.component);
        return true;
    }

    return false;
}

#scope_file
Num_Text :: #import "internal/numerics/number_text";

print_components :: (builder: *String_Builder, components: [] float) {
    append(builder, "(");

    for x, i: components {
        if i > 0 append(builder, ", ");
        Num_Text.append_number(builder, cast(float64) x, 6);
    }

    append(builder, ")");
}
