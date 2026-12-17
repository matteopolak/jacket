// test: should_fail("half float overflow")
#import "Basic";
H :: #import "Float16"(ASSERT_ON_OVERFLOW = true);

main :: () {
    H.float32_to_float16(70000.0);
    print("overflow assertion was missed\n");
}

// Cites: [@kevinw/jai-gpu, headless_ir/compute_semantics_runner.jai:1274], [@dirthutgames/emberborn-voxel, src/voxel/voxel_volume.jai:45]
//= stdout
