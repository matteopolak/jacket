// Compile-time checks and code generation shared by the vector, matrix and quaternion files.

#scope_module

Math :: #import "Math";
Basic :: #import "Basic";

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

// The member named `x` of a vector, quaternion or matrix column: its element type.
element_of :: (V: Type) -> Type {
    for struct_members(V) {
        if it.name == "x" return cast(Type) it.type;
    }

    return void;
}

// The vector type of `count` elements of the float type `T` (`Vec3`, `DVec4`): what an untyped
// literal beside a matrix or quaternion stands for.
float_vector_type :: (count: int, T: Type) -> Type {
    if T == float64 {
        if count == 2 return DVec2;
        if count == 3 return DVec3;
        return DVec4;
    }

    if count == 2 return Vec2;
    if count == 3 return Vec3;

    return Vec4;
}

type_is_float :: (T: Type) -> bool {
    return (cast(*Type_Info) T).type == .FLOAT;
}

type_is_integer :: (T: Type) -> bool {
    return (cast(*Type_Info) T).type == .INTEGER;
}

type_is_numeric :: (T: Type) -> bool {
    return type_is_float(T) || type_is_integer(T);
}

type_is_signed :: (T: Type) -> bool {
    info := cast(*Type_Info) T;
    if info.type == .FLOAT return true;
    if info.type == .INTEGER return (cast(*Type_Info_Integer) info).signed;
    return false;
}

// 16 for a vector that fills exactly 16 bytes with 4-byte lanes (Vec4, IVec4, UVec4, Vec3A), so
// it loads into one SIMD register and matches a GPU `vec4`; the element's own alignment otherwise.
lane_alignment :: (N: int, T: Type, PADDED: bool) -> int {
    size := (cast(*Type_Info) T).runtime_size;
    lanes := ifx PADDED then 4 else N;
    if size == 4 && lanes == 4 return 16;
    return size;
}

vector_parameters_valid :: (N: int, T: Type, PADDED: bool) -> bool, string {
    if N < 2 || N > 4 return false, tprint("Linear: a Vec has 2, 3 or 4 elements, not %", N);
    if !type_is_numeric(T) && T != bool return false, tprint("Linear: Vec elements are numbers or bools, not %", T);

    if PADDED && (N != 3 || (cast(*Type_Info) T).runtime_size != 4) {
        return false, tprint("Linear: only a 3-element vector of 4-byte elements can be PADDED, not Vec(%, %)", N, T);
    }

    return true, "";
}

float_parameter_valid :: (kind: string, T: Type) -> bool, string {
    if !type_is_float(T) return false, tprint("Linear: % elements are float32 or float64, not %", kind, T);
    return true, "";
}

// The short name of a vector, matrix or quaternion type (`Vec3`, `DMat4`), for error messages;
// the full polymorphic name for the others.
short_name :: (V: Type) -> string {
    Named :: struct {
        type: Type;
        name: string;
    }

    NAMES :: Named.[
        .{ Vec2, "Vec2" }, .{ Vec3, "Vec3" }, .{ Vec4, "Vec4" }, .{ Vec3A, "Vec3A" },
        .{ DVec2, "DVec2" }, .{ DVec3, "DVec3" }, .{ DVec4, "DVec4" },
        .{ IVec2, "IVec2" }, .{ IVec3, "IVec3" }, .{ IVec4, "IVec4" },
        .{ UVec2, "UVec2" }, .{ UVec3, "UVec3" }, .{ UVec4, "UVec4" },
        .{ BVec2, "BVec2" }, .{ BVec3, "BVec3" }, .{ BVec4, "BVec4" },
        .{ Mat2, "Mat2" }, .{ Mat3, "Mat3" }, .{ Mat4, "Mat4" },
        .{ DMat2, "DMat2" }, .{ DMat3, "DMat3" }, .{ DMat4, "DMat4" }, .{ Mat3A, "Mat3A" },
        .{ Quat, "Quat" }, .{ DQuat, "DQuat" },
        .{ Affine2, "Affine2" }, .{ Affine3, "Affine3" }, .{ DAffine2, "DAffine2" }, .{ DAffine3, "DAffine3" }, .{ Affine3A, "Affine3A" },
    ];

    for NAMES if it.type == V return it.name;

    return tprint("%", V);
}

// Both operands of a binary operator are the same type, whose elements support `op`.
same_operands :: (A: Type, B: Type, op: string, numeric := true) -> bool, string {
    if A != B {
        return false, tprint("Linear: `%` needs two values of one type, not % and %; convert one with convert(%, value)", op, short_name(A), short_name(B), short_name(A));
    }

    if numeric return numeric_elements(A, op);

    return true, "";
}

numeric_elements :: (V: Type, op: string) -> bool, string {
    T := element_of(V);
    if !type_is_numeric(T) return false, tprint("Linear: `%` needs number elements; % holds %", op, short_name(V), T);
    return true, "";
}

signed_elements :: (V: Type, op: string) -> bool, string {
    T := element_of(V);
    if !type_is_signed(T) return false, tprint("Linear: `%` needs signed or float elements; % holds %", op, short_name(V), T);
    return true, "";
}

integer_elements :: (V: Type, op: string) -> bool, string {
    T := element_of(V);
    if !type_is_integer(T) return false, tprint("Linear: `%` needs integer elements; % holds %", op, short_name(V), T);
    return true, "";
}

float_elements :: (V: Type, what: string) -> bool, string {
    T := element_of(V);
    if !type_is_float(T) return false, tprint("Linear: % needs float elements; % holds %; convert it first", what, short_name(V), T);
    return true, "";
}

has_lanes :: (V: Type, n: int, what: string) -> bool, string {
    count := 0;

    for struct_members(V) {
        if it.name == "x" || it.name == "y" || it.name == "z" || it.name == "w" count += 1;
    }

    if count != n return false, tprint("Linear: % needs a %-element vector, not %", what, n, short_name(V));

    return float_elements(V, what);
}

// `text` once per lane, with each `#` replaced by the lane name (`x`, `y`, `z`, `w`), for an
// `#insert` that writes a componentwise operation out in full.
per_lane :: (count: int, text: string) -> string {
    NAMES :: "xyzw";
    builder: String_Builder;

    for lane: 0..count - 1 {
        for text {
            if it == #char "#" append(*builder, NAMES[lane]);
            else append(*builder, it);
        }

        append(*builder, "\n");
    }

    return builder_to_string(*builder);
}

// `a.x OP b.x JOIN a.y OP b.y ...`, for an `#insert` of an expression over every lane.
lanes_joined :: (count: int, text: string, join: string) -> string {
    NAMES :: "xyzw";
    builder: String_Builder;

    for lane: 0..count - 1 {
        if lane append(*builder, join);

        for text {
            if it == #char "#" append(*builder, NAMES[lane]);
            else append(*builder, it);
        }
    }

    return builder_to_string(*builder);
}

// ---- Scalar helpers that work for every element type, so generic code can call them on a lane ----

scalar_abs :: inline (x: $T) -> T {
    #if #run type_is_float(T) {
        return ifx x < 0 then -x else ifx x == 0 then cast(T) 0 else x;
    } else #if #run type_is_signed(T) {
        return ifx x < 0 then -x else x;
    } else {
        return x;
    }
}

scalar_min :: inline (a: $T, b: T) -> T {
    return ifx b < a then b else a;
}

scalar_max :: inline (a: $T, b: T) -> T {
    return ifx b > a then b else a;
}

scalar_sign :: inline (x: $T) -> T {
    if x > 0 return 1;

    #if #run type_is_signed(T) {
        if x < 0 return -1;
    }

    return x;
}

// The remainder of `a / b` that is never negative: from 0 up to but not including `abs(b)`.
scalar_rem_euclid :: inline (a: $T, b: T) -> T {
    #if #run type_is_float(T) {
        size := scalar_abs(b);
        return a - size * Math.floor(a / size);
    } else {
        rem := a % b;

        #if #run type_is_signed(T) {
            if rem < 0 rem += scalar_abs(b);
        }

        return rem;
    }
}

// The quotient that goes with [scalar_rem_euclid]: `a == b * q + rem` with `rem` never negative.
scalar_div_euclid :: inline (a: $T, b: T) -> T {
    #if #run type_is_float(T) {
        size := scalar_abs(b);
        whole := Math.floor(a / size);
        return ifx b < 0 then -whole else whole;
    } else {
        quotient := a / b;

        #if #run type_is_signed(T) {
            if a % b < 0 quotient = ifx b > 0 then quotient - 1 else quotient + 1;
        }

        return quotient;
    }
}

scalar_trunc :: inline (x: $T) -> T {
    return ifx x < 0 then Math.ceil(x) else Math.floor(x);
}

scalar_round :: inline (x: $T) -> T {
    whole := scalar_trunc(x);
    if scalar_abs(x - whole) >= 0.5 whole += scalar_sign(x);
    return whole;
}

scalar_is_finite :: inline (x: $T) -> bool {
    #if #run type_is_float(T) {
        return x - x == 0;
    } else {
        return true;
    }
}

scalar_clamp :: inline (x: $T, low: T, high: T) -> T {
    return scalar_max(low, scalar_min(x, high));
}

#import "Basic";
#import "String";

// ---- Builders for the constants in the type declarations ----

axis :: ($V: Type, lane: int, value: V.T) -> V {
    result: V;
    result.e[lane] = value;
    return result;
}

lowest_value :: ($T: Type) -> T {
    #if T == float32 return -Math.FLOAT32_MAX;
    else #if T == float64 return -Math.FLOAT64_MAX;
    else #if #run type_is_signed(T) return cast,no_check(T) (cast(u64) 1 << (size_of(T) * 8 - 1));
    else return 0;
}

highest_value :: ($T: Type) -> T {
    #if T == float32 return Math.FLOAT32_MAX;
    else #if T == float64 return Math.FLOAT64_MAX;
    else #if #run type_is_signed(T) return cast,no_check(T) ((cast(u64) 1 << (size_of(T) * 8 - 1)) - 1);
    else return cast,no_check(T) 0xffff_ffff_ffff_ffff;
}

identity_columns :: ($N: int, $T: Type, $PADDED: bool) -> [N] Vec(N, T, PADDED) {
    columns: [N] Vec(N, T, PADDED);
    for 0..N - 1 columns[it].e[it] = 1;
    return columns;
}

zero_columns :: ($N: int, $T: Type, $PADDED: bool) -> [N] Vec(N, T, PADDED) {
    columns: [N] Vec(N, T, PADDED);
    return columns;
}
