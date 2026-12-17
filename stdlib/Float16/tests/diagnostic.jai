#import "Basic";
M :: #import "Math";
H :: #import "Float16";

// The bits of a half, and the half with bits `b`.
bits :: (h: H.Float16) -> u16 {
    return cast,force(u16) h;
}

half :: (b: s64) -> H.Float16 {
    return cast,force(H.Float16) cast(u16) b;
}

main :: () {
    raw: union {
        f: float;
        u: u32;
    };

    raw.f = cast(float32) (half(0x8000));
    print("decoded negative zero bits %\n", raw.u);
    print("encoded literal negative zero %\n", bits(H.float32_to_float16(-0.0)));
    print("sqrt64 equals3 %, sqrt32 equals3 %\n", M.sqrt(cast(float64) 9) == 3, M.sqrt(cast(float32) 9) == 3);

    for i: 0..65535 {
        f := cast(float32) (half(i));
        h := H.float32_to_float16(f);

        if (i & 0x7c00) == 0x7c00 && (i & 0x3ff) != 0 continue;

        if bits(h) != i {
            print("mismatch % % %\n", i, cast(s64) (f * 16777216), bits(h));
            return;
        }
    }

    print("all half patterns ok\n");
}

// Cites: [@kevinw/jai-gpu, headless_ir/compute_semantics_runner.jai:1274], [@dirthutgames/emberborn-voxel, src/voxel/voxel_volume.jai:45]
//= exit 0
