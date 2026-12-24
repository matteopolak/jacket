// Seeded, deterministic noise for procedural content: terrain, clouds, marble, stone cells, random
// offsets. Every function is a pure function of its inputs and the seed, so the same program gives
// the same result on every machine, in the interpreter and in compiled code, and you can sample
// any point without sampling the others. Points are [Vec2], [Vec3] or [Vec4] from `Extensions/Linear`.
//
// ## What each noise looks like
//
// - [gradient_noise] (Perlin improved noise), 1D to 4D: smooth, soft hills and valleys, 0 at every
//   whole-number lattice point. Cheap. Slight grain along the axes. Seed 0 matches Ken Perlin's
//   improved noise as his 2002 paper describes it.
// - [simplex_noise] (OpenSimplex2-style), 1D to 4D: smooth like gradient noise with no axis grain,
//   better for terrain seen from above and for clouds. 4D is cheaper than 4D gradient noise. A
//   [Simplex_Orientation] turns its lattice so the axes you sample across look the same in every direction.
// - [value_noise], 1D to 4D: random values blended between lattice points. Blobby and visibly
//   gridded, but the cheapest, and fine for fast randomness at low resolution.
// - [cellular] (Worley noise), 2D to 4D: distances to scattered feature points. `f1` looks like
//   bubbles or pits, `f2 - f1` like cracks, scales or stone walls, and `id` gives each cell a
//   stable random number.
//
// The first three return a number in [-1, 1], except that gradient noise in 3D and 4D is not clamped
// and reaches about 1.04 in magnitude at rare points. [Cellular] results are distances in cell units.
//
// ## Layers and warping
//
// One noise has one scale of detail. [fbm] adds octaves of it, each finer by `lacunarity` and weaker
// by `gain`, for natural-looking terrain. [ridged] folds the layers into sharp mountain ridges and
// [turbulence] into billowing clouds or fire. [warp] pushes a point around with noise before you
// sample, which twists the result into flowing, folded shapes. Describe the layers with [Fractal].
//
// ## Seeds
//
// A [Noise] holds the tables of one seed: `make_noise(seed)`. Pass a pointer to it to every call.
// Different seeds give unrelated worlds; the same seed gives the same world. The integer [hash],
// [unit_float] and [random_unit_vector] give per-cell randomness (which tree is on this tile)
// with no tables at all.
//
// ## Tiling
//
// The `_tiled` forms repeat every `period` whole lattice cells (for simplex noise, every `period` units),
// so a texture made from them has no seam when it wraps. Scale your coordinates so that the texture's width is a whole number of cells.
//
// ## A worked example
//
// ```jai
// #import "Extensions/Linear";
// // A 64 by 64 terrain height map in [0, 1]: five octaves of simplex noise, with the sample
// // points warped first so the hills fold and curve.
// n := make_noise(2024);
// layers := Fractal.{ octaves = 5, lacunarity = 2, gain = 0.5 };
// heights: [64 * 64] float32;
//
// for y: 0..63 {
//     for x: 0..63 {
//         p := Vec2.{ cast(float32) x, cast(float32) y } * 0.03;
//         bent := warp(*n, p, 0.4, .{ octaves = 2 }, .SIMPLEX);
//         heights[y * 64 + x] = fbm(*n, bent, layers, .SIMPLEX) * 0.5 + 0.5;
//     }
// }
//
// // Every value is in range, and the same seed rebuilds the same map.
// for heights assert(it >= 0 && it <= 1);
// again := make_noise(2024);
// assert(fbm(*again, warp(*again, Vec2.{ 0.9, 0.9 }, 0.4, .{ octaves = 2 }, .SIMPLEX), layers, .SIMPLEX) * 0.5 + 0.5 == heights[30 * 64 + 30]);
//
// // Stone cells: the distance to the nearest of many random points, and a random grey per cell.
// c := cellular(*n, Vec2.{ 3.3, 8.1 });
// grey := unit_float(c.id);
// assert(c.f1 <= c.f2 && grey >= 0 && grey < 1);
//
// // A texture that tiles every 8 cells: sample it at coordinates that run from 0 to 8.
// edge_a := gradient_noise_tiled(*n, Vec2.{ 0.5, 0.5 }, IVec2.{ 8, 8 });
// edge_b := gradient_noise_tiled(*n, Vec2.{ 8.5, 0.5 }, IVec2.{ 8, 8 });
// assert(edge_a == edge_b);
// ```
//
// ## Common pitfalls
//
// - Whole-number coordinates: gradient noise is exactly 0 at every integer lattice point, so
//   sampling it at `x, y` straight from pixel indices gives a flat zero image. Scale the
//   coordinates, for example `* 0.05`, so a cell spans many samples.
// - Frequency and octaves are different knobs. Scaling the coordinates changes how large the
//   features are. More octaves adds finer detail on top without moving the large shapes. A final
//   octave finer than a pixel only adds aliasing.
// - Layers are normalized: [fbm], [ridged] and [turbulence] divide by the total weight, so adding
//   octaves does not make the result larger. `fbm` is in [-1, 1], `ridged` and `turbulence` in
//   [0, 1]; with 3D or 4D gradient noise, `fbm` and `turbulence` can pass those ends by up to 0.04.
// - Precision: points are `float32`. Far from the origin (beyond a few thousand cells) the spacing
//   between samples gets coarse, and coordinates past 1e9 are clamped. Sample around a nearby
//   origin for large worlds.
// - Tiled forms need whole-number periods, except [simplex_noise_tiled], whose periods are in the units
//   of the point. Tiled simplex noise in 3D and 4D is low in contrast (typical values 0.1 and 0.05), see
//   its notes. A [Noise] is about 4 KB: pass it by pointer, do not copy it per call.
// - Hashes are for generation, not secrets.
//
// Credits: [simplex_noise] is after OpenSimplex2F by KdotJPG (CC0, https://github.com/KdotJPG/OpenSimplex2);
// `LICENSE-opensimplex2` is its text, from commit 4cd120d35bfc27096698de90d1bcbf4f9d359a3b.
// [gradient_noise] follows Ken Perlin's improved noise (SIGGRAPH 2002), and seed 0 uses his reference
// permutation. [cellular] is Worley noise (Steven Worley, 1996).

// test: timeout(120)

#import "Basic";
Math :: #import "Math";
#import "Extensions/Linear";

// ---- The noise source ----

// A seeded noise source: the lookup tables of one seed. Make one with [make_noise] and pass a
// pointer to it to every noise procedure. It is a plain value of about 4 KB with no owned memory,
// so keep it in a global or a struct, not on the hot path of a frame. Two sources made with the
// same seed give the same results, in the interpreter and in compiled code.
//
// ```jai
// #import "Extensions/Linear";
// a := make_noise(7);
// b := make_noise(7);
// assert(gradient_noise(*a, Vec2.{ 0.4, 0.9 }) == gradient_noise(*b, Vec2.{ 0.4, 0.9 }));
// ```
Noise :: struct {
    seed: u32;

    // Gradient and value noise scramble each lattice coordinate with these before the table
    // lookup. All zero for seed 0, which is Ken Perlin's reference table.
    axis: [4] u32;
    twist: u32;

    // The shuffled table that simplex noise indexes (2048 entries).
    shuffle: [2048] u16;
}

// The noise source for `seed`. Seed 0 gives Ken Perlin's reference permutation for gradient noise.
//
// ```jai
// n := make_noise(1234);
// assert(n.seed == 1234);
// ```
make_noise :: (seed: u32 = 0) -> Noise {
    n: Noise;
    n.seed = seed;

    scramble := finalize(seed);

    n.axis[0] = scramble & 255;
    n.axis[1] = (scramble >> 8) & 255;
    n.axis[2] = (scramble >> 16) & 255;
    n.axis[3] = scramble >> 24;
    n.twist = finalize(seed * 0x9e3779b1) & 255;

    fill_shuffle(*n);

    return n;
}

#scope_module

// The members of the struct type `T`, and none for any other type: an untyped literal such as
// `.{ 1, 2, 3 }` arrives as `void`, whose type info is too small to hold a member list.
struct_members :: (T: Type) -> [] Type_Info_Struct_Member {
    info := cast(*Type_Info) T;

    if info.type != .STRUCT {
        empty: [] Type_Info_Struct_Member;
        return empty;
    }

    return (cast(*Type_Info_Struct) info).members;
}

vector_is_float32 :: (V: Type, lowest: int, highest: int) -> bool, string {
    lanes := 0;
    is_float := false;

    for struct_members(V) {
        if it.name == "x" is_float = (cast(*Type_Info) it.type).type == .FLOAT && (cast(*Type_Info) it.type).runtime_size == 4;
        if it.name == "x" || it.name == "y" || it.name == "z" || it.name == "w" lanes += 1;
    }

    if !is_float || lanes < lowest || lanes > highest {
        return false, tprint("Noise: this takes a float32 vector of % to % elements (Vec2, Vec3 or Vec4), not %", lowest, highest, V);
    }

    return true, "";
}

#load "hash.jai";
#load "gradient.jai";
#load "value.jai";
#load "simplex.jai";
#load "cellular.jai";
#load "fractal.jai";
#load "simplex_gradients.jai";
