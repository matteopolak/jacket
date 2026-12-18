// Type checks and scalar helpers shared by the shape files.

#scope_module

#import "Basic";
#import "Extensions/Linear";
Math :: #import "Math";

// The members of the struct type `T`, and none for any other type: an untyped literal such as
// `.{ 1, 2, 3 }` arrives as `void`, whose type info is too small to hold a member list.
struct_members :: (T: Type) -> [] Type_Info_Struct_Member {
    info := cast(*Type_Info) T;

    if info.type != .STRUCT {
        empty: [] Type_Info_Struct_Member;
        return empty;
    }

    return (cast(*Type_Info_Struct) info).members;
}

shape_parameters_valid :: (kind: string, N: int, T: Type) -> bool, string {
    if N != 2 && N != 3 return false, tprint("Geometry: a % is 2- or 3-dimensional, not %", kind, N);
    if (cast(*Type_Info) T).type != .FLOAT return false, tprint("Geometry: % elements are float32 or float64, not %", kind, T);
    return true, "";
}

// ---- Scalar helpers ----

smin :: inline (a: $T, b: T) -> T {
    return ifx b < a then b else a;
}

smax :: inline (a: $T, b: T) -> T {
    return ifx b > a then b else a;
}

sabs :: inline (x: $T) -> T {
    return ifx x < 0 then -x else ifx x == 0 then cast(T) 0 else x;
}

sclamp :: inline (x: $T, low: T, high: T) -> T {
    return smax(low, smin(x, high));
}

// The largest finite value of the float type `T`.
big :: ($T: Type) -> T {
    #if T == float32 return Math.FLOAT32_MAX;
    else return Math.FLOAT64_MAX;
}

// Positive infinity of the float type `T`.
infinity :: ($T: Type) -> T {
    #if T == float32 return Math.FLOAT32_INFINITY;
    else return Math.FLOAT64_INFINITY;
}

root :: inline (x: $T) -> T {
    return Math.sqrt(x);
}

half :: inline (x: $T) -> T {
    return x * cast(T) 0.5;
}

// ---- Shape kinds ----

// The kind of a shape type, so that one procedure can take every pair of shapes and pick the
// algorithm at compile time. `NONE` is anything that is not a shape of this module.
Shape_Kind :: enum u8 {
    NONE;
    SPHERE;
    AABB;
    OBB;
    CAPSULE;
    SEGMENT;
    TRIANGLE;
    PLANE;
    RAY;
    FRUSTUM;
}

shape_kind :: (S: Type) -> Shape_Kind {
    info := cast(*Type_Info) S;
    if info.type != .STRUCT return .NONE;

    source := (cast(*Type_Info_Struct) info).polymorph_source_struct;
    if source == type_info(Sphere) return .SPHERE;
    if source == type_info(Aabb) return .AABB;
    if source == type_info(Obb) return .OBB;
    if source == type_info(Capsule) return .CAPSULE;
    if source == type_info(Segment) return .SEGMENT;
    if source == type_info(Triangle) return .TRIANGLE;
    if source == type_info(Plane) return .PLANE;
    if source == type_info(Ray) return .RAY;
    if source == type_info(Frustum_Of) return .FRUSTUM;

    return .NONE;
}

// The number of elements of a vector type.
lane_count :: (V: Type) -> int {
    count := 0;

    for struct_members(V) {
        if it.name == "x" || it.name == "y" || it.name == "z" || it.name == "w" count += 1;
    }

    return count;
}

// The element type of a vector type.
element_of :: (V: Type) -> Type {
    for struct_members(V) {
        if it.name == "x" return cast(Type) it.type;
    }

    return void;
}

// The vector type a shape is built from: its `center`, `a`, `min`, `origin` or `normal`.
shape_vector :: (S: Type) -> Type {
    if shape_kind(S) == .FRUSTUM {
        for struct_members(S) {
            if it.name == "planes" return shape_vector(cast(Type) (cast(*Type_Info_Array) it.type).element_type);
        }
    }

    for struct_members(S) {
        if it.name == "center" || it.name == "a" || it.name == "min" || it.name == "origin" || it.name == "normal" {
            return cast(Type) it.type;
        }
    }

    return void;
}

// The shape's dimension: 3 for a frustum, otherwise its `N`.
shape_dimension :: (S: Type) -> int {
    return lane_count(shape_vector(S));
}

// The shape's element type, `float32` or `float64`.
shape_element :: (S: Type) -> Type {
    return element_of(shape_vector(S));
}

// Rank used to put a pair of shapes in a fixed order: spheres first, then boxes, rounded shapes
// and flat ones, then planes, rays and frustums.
kind_rank :: (S: Type) -> int {
    return cast(int) shape_kind(S);
}

// A solid shape the point queries take: sphere, box, oriented box, capsule, segment or triangle.
is_solid_kind :: (kind: Shape_Kind) -> bool {
    return kind == .SPHERE || kind == .AABB || kind == .OBB || kind == .CAPSULE || kind == .SEGMENT || kind == .TRIANGLE;
}

// Whether two shapes (or a shape and a ray) share a dimension and a float type.
shapes_agree :: (A: Type, B: Type, what: string) -> bool, string {
    if shape_dimension(A) != shape_dimension(B) || shape_element(A) != shape_element(B) {
        return false, tprint("Geometry: % needs shapes of one dimension and float type, not % and %", what, A, B);
    }

    return true, "";
}
