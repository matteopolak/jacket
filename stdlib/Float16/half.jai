#import "Math";
#import "Basic";

// The built-in `float16`. `cast,force(u16) h` gives its raw bits and `cast,force(Float16) bits` builds one from them.
//
// ```jai
// one := float32_to_float16(1.0);
// assert(cast,force(u16) one == 0x3c00);
// assert(float16_to_float32(cast,force(Float16) cast(u16) 0x4000) == 2.0);
// ```
// Sources: [@kevinw/peel, modules/Shader_Metaprogram.jai:59], [@kevinw/jai-gpu, headless_ir/compute_semantics_runner.jai:1274]
Float16 :: float16;

// Two `Float16` components. Convert with [vector2_float32] and [vector2_float16].
//
// ```jai
// #import "Math";
// h := vector2_float16(xy(1, 2));
// assert(h.y == 2);
// ```
Vector2_Float16 :: struct {
    x, y: Float16;
}

// Three `Float16` components. Convert with [vector3_float32] and [vector3_float16].
Vector3_Float16 :: struct {
    x, y, z: Float16;
}

// Four `Float16` components. Convert with [vector4_float32] and [vector4_float16].
Vector4_Float16 :: struct {
    x, y, z, w: Float16;
}

// A 3x3 matrix of `Float16` with the same fields as `Math.Matrix3` (`_11` to `_33`). Convert with [matrix3_float32] and [matrix3_float16].
Matrix3_Float16 :: struct {
    _11, _12, _13, _21, _22, _23, _31, _32, _33: Float16;
    #overlay(_11) floats: [9] Float16;
}

// Converts a `Vector2_Float16` to a `Math.Vector2`, exactly.
//
// ```jai
// #import "Math";
// v := vector2_float32(vector2_float16(xy(3, 4)));
// assert(v.x == 3 && v.y == 4);
// ```
vector2_float32 :: (v: Vector2_Float16) -> Vector2 {
    return .{ v.x, v.y };
}

// Converts a `Vector3_Float16` to a `Math.Vector3`, exactly.
//
// ```jai
// #import "Math";
// v := vector3_float32(vector3_float16(xyz(1, 2, 3)));
// assert(v.z == 3);
// ```
vector3_float32 :: (v: Vector3_Float16) -> Vector3 {
    return .{ v.x, v.y, v.z };
}

// Converts a `Vector4_Float16` to a `Math.Vector4`, exactly.
//
// ```jai
// #import "Math";
// h := vector4_float16(xyzw(0.5, -2, 8, 70000));
// v := vector4_float32(h);
// assert(v.x == 0.5 && v.y == -2 && v.z == 8);
// assert(v.w > 1.0e30); // 70000 overflowed to infinity in half precision
// ```
vector4_float32 :: (v: Vector4_Float16) -> Vector4 {
    return .{ v.x, v.y, v.z, v.w };
}

// Converts a `Math.Vector2` to half precision.
//
// ```jai
// #import "Math";
// h := vector2_float16(xy(0.5, -4));
// v := vector2_float32(h);
// assert(v.x == 0.5 && v.y == -4);
// ```
vector2_float16 :: (v: Vector2) -> Vector2_Float16 {
    return .{ float_to_half_fast3(v.x), float_to_half_fast3(v.y) };
}

// Converts a `Math.Vector3` to half precision.
//
// ```jai
// #import "Math";
// h := vector3_float16(xyz(1, 2, 3));
// v := vector3_float32(h);
// assert(v.x == 1 && v.y == 2 && v.z == 3);
// ```
vector3_float16 :: (v: Vector3) -> Vector3_Float16 {
    return .{ float_to_half_fast3(v.x), float_to_half_fast3(v.y), float_to_half_fast3(v.z) };
}

// Converts a `Math.Vector4` to half precision.
//
// ```jai
// #import "Math";
// h := vector4_float16(xyzw(1, 2, 3, 70000));
// assert(h.w > 65504); // 70000 overflows to infinity
// assert(h.y == 2);
// ```
vector4_float16 :: (v: Vector4) -> Vector4_Float16 {
    return .{ float_to_half_fast3(v.x), float_to_half_fast3(v.y), float_to_half_fast3(v.z), float_to_half_fast3(v.w) };
}

// Converts a `Math.Matrix3` to half precision, element by element.
//
// ```jai
// #import "Math";
// m := Matrix3_Identity;
// h := matrix3_float16(m);
// assert(h._11 == 1 && h._12 == 0);
// assert(matrix3_float32(h)._22 == 1.0);
// ```
matrix3_float16 :: (s: Matrix3) -> Matrix3_Float16 {
    r: Matrix3_Float16;
    for i: 0..8 r.floats[i] = float_to_half_fast3(s.floats[i]);
    return r;
}

// Converts a `Matrix3_Float16` back to a `Math.Matrix3`, exactly.
//
// ```jai
// #import "Math";
// h := matrix3_float16(Matrix3_Identity);
// assert(matrix3_float32(h)._11 == 1.0);
// ```
matrix3_float32 :: (s: Matrix3_Float16) -> Matrix3 {
    r: Matrix3;
    for i: 0..8 r.floats[i] = s.floats[i];
    return r;
}

// Converts a `float32` to the nearest half; the usual name for `float_to_half_fast3`.
//
// ```jai
// assert(cast,force(u16) float32_to_float16(-2.0) == 0xc000);
// ```
// Sources: [@kevinw/peel, modules/Gizmo/module.jai:207], [@kevinw/jai-gpu, ir_pipeline/spv_binary_module.jai:757], [@dirthutgames/emberborn-voxel, src/voxel/voxel_volume.jai:45]
float32_to_float16 :: float_to_half_fast3;
// Converts a half to `float32`; the usual name for `half_to_float_fast4`.
//
// ```jai
// assert(float16_to_float32(cast,force(Float16) cast(u16) 0x4000) == 2.0);
// ```
float16_to_float32 :: half_to_float_fast4;

// Converts a half to `float32`, as the implicit conversion does. It is exact, including subnormals, signed zero, infinities and NaN.
//
// ```jai
// bits :: (b: u16) -> Float16 {
//     return cast,force(Float16) b;
// }
// assert(half_to_float_fast4(bits(0x3c00)) == 1.0);
// assert(half_to_float_fast4(bits(0xc000)) == -2.0);
// assert(half_to_float_fast4(bits(0x7bff)) == 65504.0);
// assert(half_to_float_fast4(bits(0x0001)) == 5.9604644775390625e-8); // smallest subnormal
// ```
half_to_float_fast4 :: (h: Float16) -> float32 {
    return h;
}

// Converts a `float32` to the nearest half, rounding ties to even, as `cast(Float16)` does.
//
// - From 65520 up the result is infinity (or a failed assert with `ASSERT_ON_OVERFLOW`).
// - Tiny values become subnormals, and ones too small for that become zero.
// - A NaN stays a NaN.
//
// ```jai
// assert(cast,force(u16) float_to_half_fast3(1.0) == 0x3c00);
// assert(cast,force(u16) float_to_half_fast3(-2.0) == 0xc000);
// assert(cast,force(u16) float_to_half_fast3(65504.0) == 0x7bff);
// assert(cast,force(u16) float_to_half_fast3(1.0 / 3.0) == 0x3555);
// assert(cast,force(u16) float_to_half_fast3(100000.0) == 0x7c00); // overflow: infinity
// assert(cast,force(u16) float_to_half_fast3(cast(float32) 1.00048828125) == 0x3c00); // tie rounds to even
// ```
float_to_half_fast3 :: (_f: float32) -> Float16 {
    h := cast(Float16) _f;

    #if ASSERT_ON_OVERFLOW {
        // A finite value that became infinity.
        back: float32 = h;
        assert(_f - _f != 0 || back - back == 0, "half float overflow");
    }

    return h;
}
