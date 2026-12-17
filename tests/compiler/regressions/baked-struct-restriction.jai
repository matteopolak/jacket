// `$V/Vec3` where `Vec3 :: #bake_arguments Vector(N = 3)` accepts `Vector(T, 3)` only.
#import "Basic";

Vector :: struct(T: Type, N: int) {
    data: [N] T;
}

Vec2 :: #bake_arguments Vector(N = 2);
Vec3 :: #bake_arguments Vector(N = 3);

which :: (v: $V/Vec2) -> int {
    return 2;
}

which :: (v: $V/Vec3) -> int {
    return 3;
}

main :: () {
    a: Vector(float32, 3);
    b: Vector(int, 2);

    if which(a) != 3 exit(1);
    if which(b) != 2 exit(2);

    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Basic.exit assertion/termination path"]
// Cites: [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 2:06:34], [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:19:29]
