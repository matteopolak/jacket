// Every name Linear shares with Math, Basic or another game module (Math and Basic first, then Linear and the other game modules), called unqualified:
// none is ambiguous.
#import "Basic";
#import "Math";
#import "Extensions/Linear";
#import "Extensions/Color";
#import "Extensions/Ease";
#import "Extensions/Geometry";
#import "Extensions/Spatial";
#import "Extensions/Noise";
#import "Extensions/Pack";
#import "Extensions/Gltf";
#import "Extensions/Testing";

shared_names_resolve_with_every_game_module :: () {
    x: float32 = 0.5;
    y: float64 = 0.25;
    n: s32 = -3;
    v := Vec3.{ 1, -2, 3 };
    w := Vec3.{ 4, 5, 6 };
    q := Quat.IDENTITY;
    m := Mat4.IDENTITY;

    scalar := sin(x) + cos(x) + tan(x) + asin(x) + acos(x) + atan(x) + atan2(x, x) + sqrt(x) + exp(x) + log(x) + pow(x, x) + floor(x) + ceil(x) + abs(x);
    wide := sin(y) + cos(y) + tan(y) + asin(y) + acos(y) + atan(y) + atan2(y, y) + sqrt(y) + exp(y) + log(y) + pow(y, y) + floor(y) + ceil(y) + abs(y);

    expect(!is_nan(scalar) && !is_nan(wide), "scalar procedures");
    pi, tau := PI, TAU;

    expect(abs(n) == 3 && min(1, 2) == 1 && max(1.0, 2.0) == 2 && clamp(5, 0, 3) == 3, "abs, min, max and clamp");
    expect(pi == 0h40490FDB && tau == 0h40C90FDB, "constants");
    expect(min(v, w) == v && max(v, w) == w && abs(v) == Vec3.{ 1, 2, 3 } && floor(v) == v && clamp(v, w, w) == w, "vector forms");
    expect(dot(v, w) == 12 && cross(v, w) == Vec3.{ -27, 6, 13 } && distance(v, w) == length(w - v), "dot, cross and distance");
    expect(mix(v, w, 0.5) == Vec3.{ 2.5, 1.5, 4.5 } && mix(x, 2, 0.5) == 1.25 && round(x) == 1 && trunc(x) == 0, "mix, round and trunc");
    expect(conjugate(q) == q && inverse(q) == q && nlerp(q, q, 0.5) == q && slerp(q, q, 0.5) == q, "quaternions");
    expect(transpose(m) == m && determinant(m) == 1 && inverse(m) == m && transform_point(m, v) == v && normalize(Vec3.{ 0, 3, 0 }) == Vec3.Y, "matrices");

    // One name from each of the other game modules, so every import is used.
    gltf: Gltf_Ior;
    grid: Grid(2, float32, s64);
    noise: Noise;

    expect(in_quad(x) == 0.25 && pack_unorm8(1.0) == 255, "Ease and Pack");
    expect(gltf.ior == 1.5 && grid.items.count == 0 && noise.seed == 0, "Gltf, Spatial and Noise");
    expect(to_linear(Srgb8.{ 0, 0, 0 }).r == 0 && size_of(Aabb2) == 16, "Color and Geometry");
} @test
