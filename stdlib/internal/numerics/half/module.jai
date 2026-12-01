#module_parameters(ASSERT_ON_OVERFLOW := false);
Float16 :: float16;

Vector2_Float16 :: struct {
    x, y: Float16;
}

Vector3_Float16 :: struct {
    x, y, z: Float16;
}

Vector4_Float16 :: struct {
    x, y, z, w: Float16;
}

Matrix3_Float16 :: struct {
    _11, _12, _13, _21, _22, _23, _31, _32, _33: Float16;
    #overlay(_11) floats: [9] Float16;
}

vector2_float32 :: (v: Vector2_Float16) -> Vector2 {
    return .{ v.x, v.y };
}

vector3_float32 :: (v: Vector3_Float16) -> Vector3 {
    return .{ v.x, v.y, v.z };
}

vector4_float32 :: (v: Vector4_Float16) -> Vector4 {
    return .{ v.x, v.y, v.z, v.w };
}

vector2_float16 :: (v: Vector2) -> Vector2_Float16 {
    return .{ float_to_half_fast3(v.x), float_to_half_fast3(v.y) };
}

vector3_float16 :: (v: Vector3) -> Vector3_Float16 {
    return .{ float_to_half_fast3(v.x), float_to_half_fast3(v.y), float_to_half_fast3(v.z) };
}

vector4_float16 :: (v: Vector4) -> Vector4_Float16 {
    return .{ float_to_half_fast3(v.x), float_to_half_fast3(v.y), float_to_half_fast3(v.z), float_to_half_fast3(v.w) };
}

matrix3_float16 :: (s: Matrix3) -> Matrix3_Float16 {
    r: Matrix3_Float16;
    for i: 0..8 r.floats[i] = float_to_half_fast3(s.floats[i]);
    return r;
}

matrix3_float32 :: (s: Matrix3_Float16) -> Matrix3 {
    r: Matrix3;
    for i: 0..8 r.floats[i] = s.floats[i];
    return r;
}

float32_to_float16 :: float_to_half_fast3;
float16_to_float32 :: half_to_float_fast4;

half_to_float_fast4 :: (h: Float16) -> float32 {
    return h;
}

float_to_half_fast3 :: (_f: float32) -> Float16 {
    h := cast(Float16) _f;

    #if ASSERT_ON_OVERFLOW {
        // A finite value that became infinity.
        back: float32 = h;
        assert(_f - _f != 0 || back - back == 0, "half float overflow");
    }

    return h;
}

#scope_file
#import "Math";
#import "Basic";
