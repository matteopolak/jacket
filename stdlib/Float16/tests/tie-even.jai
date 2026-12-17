// float32 to float16 rounds to nearest, ties to even: halfway between two halves goes to the
// one whose last bit is 0, in a cast, through the Float16 module, and folded at compile time.
#import "Basic";
H :: #import "Float16";

bits :: (h: float16) -> u16 {
    return (cast(*u16) *h).*;
}

main :: () {
    // 1 + 2^-11 lies halfway between 1 (0x3c00) and 1 + 2^-10 (0x3c01): even is 0x3c00.
    below := cast(float32) 1.00048828125;
    // 1 + 3 * 2^-11 lies halfway between 0x3c01 and 0x3c02: even is 0x3c02.
    above := cast(float32) 1.00146484375;
    // Just past the first halfway point rounds up.
    past: float32 = 1.0004884;

    assert(bits(cast(float16) below) == 0x3c00);
    assert(bits(cast(float16) above) == 0x3c02);
    assert(bits(cast(float16) past) == 0x3c01);
    assert(bits(H.float32_to_float16(below)) == 0x3c00);
    assert(bits(H.float32_to_float16(above)) == 0x3c02);

    // The same ties in the subnormal range, in units of 2^-24.
    half_unit: float32 = 0h33000000; // 2^-25: halfway between 0 and the smallest subnormal
    three_halves: float32 = 0h33C00000; // 1.5 * 2^-24: halfway between 1 and 2 units

    assert(bits(cast(float16) half_unit) == 0x0000);
    assert(bits(cast(float16) three_halves) == 0x0002);

    // 65520 is halfway between the largest half, 65504, and the next step, so it becomes
    // infinity; just below it stays finite.
    assert(bits(cast(float16) cast(float32) 65520) == 0x7c00);
    assert(bits(cast(float16) cast(float32) 65519) == 0x7bff);

    FOLDED :: cast(float16) cast(float32) 1.00048828125;
    folded := FOLDED;

    assert(bits(folded) == 0x3c00);

    print("ok\n");
}

// Cites: [@kevinw/jai-gpu, headless_ir/compute_semantics_runner.jai:1274], [@dirthutgames/emberborn-voxel, src/voxel/voxel_volume.jai:45]
//= stdout
//| ok
