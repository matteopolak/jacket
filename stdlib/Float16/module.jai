// Conversion to the built-in `float16`.
//
// `Float16` is `float16`, the IEEE half-precision type: `cast(float16) x` rounds to the nearest half and a half widens to `float32` without a cast. [float32_to_float16] is that cast under its usual name. Halves have about three decimal digits and top out at 65504.
//
// ```jai
// half := float32_to_float16(1.5);
// back: float32 = half;
// assert(back == 1.5);
// ```

#module_parameters(
    // Fails an assert when a finite value is too large for a half, instead of making it infinity.
    ASSERT_ON_OVERFLOW := false
);

#scope_file
#load "half.jai";
