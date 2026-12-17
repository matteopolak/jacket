#import "Basic";
M :: #import "Math";
H :: #import "Float16";
S :: #import "Sloppy_Math";
C :: #import "Color_Interpolation";

// The bits of a half, and the half with bits `b`.
bits :: (h: H.Float16) -> u16 {
    return cast,force(u16) h;
}

half :: (b: s64) -> H.Float16 {
    return cast,force(H.Float16) cast(u16) b;
}

main :: () {
    assert(M.frac(-1.25) == 0.75);
    assert(M.sqrt(cast(float64) 9) == 3);
    v := M.xyz(0.01, 0.0, 0.0);
    n := M.normalize(*v, epsilon = 0.001);

    assert(M.abs(n - 0.01) < 0.000001 && v.x == 1);
    a := M.Matrix3_Identity;
    a._33 = 0.001;
    ok, b := M.inverse(a);

    assert(ok && M.abs(b._33 - 1000) < 0.001);
    a._33 = 0;
    ok, b = M.inverse(a);
    assert(!ok && b._11 == a._11 && b._33 == 0);
    z: M.Matrix4;
    ok4, inv4 := M.inverse(z);

    assert(!ok4 && inv4._11 == 1 && inv4._44 == 1);
    assert(type_info(M.Vector3).name == "Vector3");
    assert(type_info(H.Float16) == type_info(float16));

    for i: 0..65535 {
        h := half(i);
        f := cast(float32) (h);
        back := H.float32_to_float16(f);

        if (i & 0x7c00) == 0x7c00 && (i & 0x3ff) != 0 {
            assert(M.isnan(f));
            assert((bits(back) & 0x7c00) == 0x7c00 && (bits(back) & 0x3ff) != 0);
            assert((bits(back) & 0x8000) == (i & 0x8000));
        } else assert(bits(back) == i);
    }

    for i: 0..0x7bfe {
        low := cast(float32) (half(i));
        high := cast(float32) (half(i + 1));
        midpoint := (low + high) / 2;
        expected := i + (i & 1);

        assert(bits(H.float32_to_float16(midpoint)) == expected);
        assert(bits(H.float32_to_float16(-midpoint)) == (expected | 0x8000));
    }

    assert(bits(H.float32_to_float16(65520.0)) == 0x7c00);
    assert(bits(H.float32_to_float16(cast(float32) 1.00048828125)) == 0x3c00);
    assert(bits(H.float32_to_float16(cast(float32) 1.00146484375)) == 0x3c02);
    assert(S.values_are_close(M.xy(0), M.xy(0.0001)));
    r := C.hsv_to_rgb(M.xyz(120, 1, 1));

    assert(r.x == 0 && r.y == 1 && r.z == 0);
    print("numerics core ok\n");
}

// Cites: [@dirthutgames/emberborn-voxel, src/voxel/voxel_volume.jai:45], [@kevinw/jai-gpu, headless_ir/compute_semantics_runner.jai:1274]
//= stdout
//| numerics core ok
//= exit 0
