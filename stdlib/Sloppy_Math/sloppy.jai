#import "Basic";

// True when `abs(f)` is at most `epsilon`, which is `0.0001` unless given. The bound is inclusive, and a NaN is never approximately zero.
//
// The default is an absolute tolerance chosen for values near 1; it is far too large for values measured in micro-units and too small for large ones.
//
// ```jai
// assert(is_approximately_zero(0.00005));
// assert(is_approximately_zero(-0.00005));
// assert(!is_approximately_zero(0.01));
// assert(is_approximately_zero(0.01, 0.1));
// ```
is_approximately_zero :: (f: float, epsilon := DEFAULT_EPSILON) -> bool {
    return Math.abs(f) <= epsilon;
}

// True when `f0` and `f1` differ by at most `epsilon` (`0.0001` unless given). The test is absolute, not relative, and the bound is inclusive.
//
// The `Vector2` and `Vector3` overloads compare every component with the same `epsilon`. Any NaN component makes the answer false, and two infinities of the same sign are not close (their difference is NaN).
//
// ```jai
// #import "Math";
// assert(values_are_close(1.0, 1.00005));
// assert(!values_are_close(1.0, 1.01));
// assert(values_are_close(1.0, 1.01, 0.1));
// assert(values_are_close(xyz(1, 2, 3), xyz(1, 2, 3.00001)));
// assert(!values_are_close(xy(1, 2), xy(1, 3)));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:742], [@beattiecameron/gltf_parser, example.jai:178], [@sjbarras/gltf_parser, example.jai:178]
values_are_close :: (f0: float, f1: float, epsilon := DEFAULT_EPSILON) -> bool {
    return Math.abs(f0 - f1) <= epsilon;
}

// True when `f0` and `f1` differ by at most `epsilon` (`0.0001` unless given). The test is absolute, not relative, and the bound is inclusive.
//
// The `Vector2` and `Vector3` overloads compare every component with the same `epsilon`. Any NaN component makes the answer false, and two infinities of the same sign are not close (their difference is NaN).
//
// ```jai
// #import "Math";
// assert(values_are_close(1.0, 1.00005));
// assert(!values_are_close(1.0, 1.01));
// assert(values_are_close(1.0, 1.01, 0.1));
// assert(values_are_close(xyz(1, 2, 3), xyz(1, 2, 3.00001)));
// assert(!values_are_close(xy(1, 2), xy(1, 3)));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:742], [@beattiecameron/gltf_parser, example.jai:178], [@sjbarras/gltf_parser, example.jai:178]
values_are_close :: (a: Math.Vector2, b: Math.Vector2, epsilon := DEFAULT_EPSILON) -> bool {
    return values_are_close(a.x, b.x, epsilon) && values_are_close(a.y, b.y, epsilon);
}

// True when `f0` and `f1` differ by at most `epsilon` (`0.0001` unless given). The test is absolute, not relative, and the bound is inclusive.
//
// The `Vector2` and `Vector3` overloads compare every component with the same `epsilon`. Any NaN component makes the answer false, and two infinities of the same sign are not close (their difference is NaN).
//
// ```jai
// #import "Math";
// assert(values_are_close(1.0, 1.00005));
// assert(!values_are_close(1.0, 1.01));
// assert(values_are_close(1.0, 1.01, 0.1));
// assert(values_are_close(xyz(1, 2, 3), xyz(1, 2, 3.00001)));
// assert(!values_are_close(xy(1, 2), xy(1, 3)));
// ```
// Sources: [@murky15/codebase, code/archive/bean_game/main.jai:742], [@beattiecameron/gltf_parser, example.jai:178], [@sjbarras/gltf_parser, example.jai:178]
values_are_close :: (a: Math.Vector3, b: Math.Vector3, epsilon := DEFAULT_EPSILON) -> bool {
    return values_are_close(a.x, b.x, epsilon) && values_are_close(a.y, b.y, epsilon) && values_are_close(a.z, b.z, epsilon);
}

// The largest finite value of the numeric type `T`: `255` for `u8`, `Math.FLOAT32_MAX` for `float32`. Any non-numeric type fails an assert.
//
// ```jai
// #import "Math";
// assert(max_of_type(u8) == 255);
// assert(max_of_type(s64) == 9223372036854775807);
// assert(max_of_type(u64) == 0xFFFF_FFFF_FFFF_FFFF);
// assert(max_of_type(float32) == FLOAT32_MAX);
// ```
// Sources: [@nemoinfo/tensor, .old/tensor.jai:97], [@dstasio/vulkan_sandbox, source/collision.jai:321], [@nohenry/jai_os, modules/Gpu/virtio.jai:134]
max_of_type :: inline ($T: Type) -> T {
    #if T == float32 return Math.FLOAT32_MAX;
    else #if T == float64 return Math.FLOAT64_MAX;
    else {
        info := cast(*Type_Info_Integer) T;
        assert(info.type == .INTEGER, "numeric type required");
        if info.signed return cast(T) (((cast(u64) 1) << (size_of(T) * 8 - 1)) - 1);
        return cast,trunc(T) 0xffff_ffff_ffff_ffff;
    }
}

// The smallest value of the numeric type `T`: the lowest integer, so `-128` for `s8` and `0` for any unsigned type.
//
// For `float32` and `float64` this is the smallest positive normal number (`Math.FLOAT32_MIN`), not the most
// negative finite value; use `-max_of_type(float32)` for that. Any other type fails an assert.
//
// ```jai
// assert(min_of_type(s8) == -128);
// assert(min_of_type(s32) == -2147483648);
// assert(min_of_type(u16) == 0);
// assert(min_of_type(float32) > 0);
// ```
// Sources: [@dstasio/vulkan_sandbox, source/collision.jai:414]
min_of_type :: inline ($T: Type) -> T {
    #if T == float32 return Math.FLOAT32_MIN;
    else #if T == float64 return Math.FLOAT64_MIN;
    else {
        info := cast(*Type_Info_Integer) T;
        assert(info.type == .INTEGER, "numeric type required");
        if info.signed return cast,trunc(T) ((cast(u64) 1) << (size_of(T) * 8 - 1));
        return 0;
    }
}

#scope_file
DEFAULT_EPSILON :: 0.0001;

Math :: #import "Math";
