#import "Basic";

// The built-in `float16`. `cast,force(u16) h` gives its raw bits and `cast,force(Float16) bits` builds one from them.
//
// ```jai
// one := float32_to_float16(1.0);
// assert(cast,force(u16) one == 0x3c00);
// two: float32 = cast,force(Float16) cast(u16) 0x4000;
// assert(two == 2.0);
// ```
// Sources: [@kevinw/peel, modules/Shader_Metaprogram.jai:59], [@kevinw/jai-gpu, headless_ir/compute_semantics_runner.jai:1274]
Float16 :: float16;

// Converts a `float32` to the nearest half, rounding ties to even, as `cast(Float16)` does.
//
// - From 65520 up the result is infinity (or a failed assert with `ASSERT_ON_OVERFLOW`).
// - Tiny values become subnormals, and ones too small for that become zero.
// - A NaN stays a NaN.
//
// ```jai
// assert(cast,force(u16) float32_to_float16(1.0) == 0x3c00);
// assert(cast,force(u16) float32_to_float16(-2.0) == 0xc000);
// assert(cast,force(u16) float32_to_float16(65504.0) == 0x7bff);
// assert(cast,force(u16) float32_to_float16(1.0 / 3.0) == 0x3555);
// assert(cast,force(u16) float32_to_float16(100000.0) == 0x7c00); // overflow: infinity
// assert(cast,force(u16) float32_to_float16(cast(float32) 1.00048828125) == 0x3c00); // tie rounds to even
// ```
// Sources: [@kevinw/peel, modules/Gizmo/module.jai:207], [@kevinw/jai-gpu, ir_pipeline/spv_binary_module.jai:757], [@dirthutgames/emberborn-voxel, src/voxel/voxel_volume.jai:45]
float32_to_float16 :: (value: float32) -> Float16 {
    half := cast(Float16) value;

    #if ASSERT_ON_OVERFLOW {
        // A finite value that became infinity.
        widened: float32 = half;
        assert(value - value != 0 || widened - widened == 0, "half float overflow");
    }

    return half;
}
