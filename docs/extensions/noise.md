# Noise

`Extensions/Noise` has seeded, deterministic noise for terrain, clouds, textures and placement: gradient (Perlin), simplex, value and cellular noise, fractal layering, domain warping, tiling forms and a cheap integer hash. Points are the `Vec2`, `Vec3` and `Vec4` of [`Linear`](linear.md). The module's header is a longer tutorial with a terrain example.

```jai
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Noise";

main :: () {
    noise := make_noise(2024);
    p := Vec2.{ 12.5, 40.25 } * 0.03;

    height := fbm(*noise, warp(*noise, p, 0.4), .{ octaves = 5 }, .SIMPLEX) * 0.5 + 0.5;
    cell := cellular(*noise, p * 4);
    print("% % %\n", height, cell.f1 <= cell.f2, gradient_noise(*noise, Vec2.{ 3, 7 }));
}
```

```text
0.368228 true 0
```

`make_noise(seed)` returns a `Noise`, the lookup tables of one seed: about 4 KB with no owned memory, passed by pointer to every call. The same seed gives the same values on every machine, interpreted or compiled, and seed 0 is Ken Perlin's reference table for gradient noise.

## Kinds

| Procedure | Dimensions | Range | Looks like |
| --- | --- | --- | --- |
| `gradient_noise` | 1 to 4 | [-1, 1] | soft hills, 0 at every whole-number point, slight axis grain |
| `simplex_noise` | 1 to 4 | [-1, 1] | the same without the axis grain |
| `value_noise` | 1 to 4 | [-1, 1] | blobs between random lattice values, visibly gridded |
| `cellular` | 2 to 4 | distances | cells, returned as a `Cellular` with `f1`, `f2` and `id` |

Because gradient noise is 0 at every integer point, sampling it at pixel indices gives a flat image, so scale coordinates until a cell spans many samples. Points are `float32`, so beyond a few thousand cells from the origin sampling gets coarse, and coordinates past about 1e9 are clamped.

`cellular(*noise, p, distance, jitter)` finds the nearest and second nearest of one random feature point per cell: `f1` is the distance to the nearest (bubbles), `f2 - f1` is zero on cell borders (cracks, scales) and `id` hashes the nearest cell for a stable random value per cell. `distance` is `EUCLIDEAN`, `SQUARED`, `MANHATTAN` or `CHEBYSHEV` and `jitter`, 0 to 1, how far a point may stray from its cell's center. `f1` and `f2` are exact for any of these, the search widening past the neighbouring cells while one could still hold a closer point.

`simplex_noise(*noise, p, orientation)` can rotate the lattice so that the axes you sample across look the same in every direction, leaving the others odd. There is `IMPROVE_X` in 2D for stepping along x in the inner loop, `IMPROVE_XY` or `IMPROVE_XZ` in 3D for terrain seen from above (z is height or time) or with y up, and in 4D `IMPROVE_XYZ` and its `_XY` and `_XZ` forms for animated volumes (w is time) or `IMPROVE_XY_ZW` for two planes. The default is `CLASSIC`, an orientation that doesn't exist for a dimension is an error, and the transforms are those of the published OpenSimplex2 source.

## Fractals, warping and tiling

`fbm` (range [-1, 1], rolling terrain and clouds), `ridged` ([0, 1], sharp ridges) and `turbulence` ([0, 1], billows and fire) sum octaves of `.GRADIENT`, `.SIMPLEX` or `.VALUE` noise. `Fractal` sets `octaves` (4), `lacunarity`, the frequency step between octaves (2), and `gain`, the weight step (0.5), and the sum is divided by the total weight so more octaves never widen the range. Scaling coordinates sets the size of features and adding octaves adds finer detail.

`warp(*noise, p, strength)` moves each axis of `p` by a different `fbm` sample, at most `strength`, so sampling at the result folds and twists the pattern. `sample_noise(*noise, p, kind)` takes one octave of a kind chosen at run time.

`gradient_noise_tiled`, `value_noise_tiled`, `cellular_tiled`, `simplex_noise_tiled`, `fbm_tiled`, `ridged_tiled` and `turbulence_tiled` repeat every `period` whole cells, so a texture sampled from 0 to `period` wraps without a seam, and in a tiled `fbm` each octave's period scales with its frequency, which rounds `lacunarity` to a whole number. `simplex_noise_tiled` takes periods in the point's units, in 1D to 4D, by winding each axis onto a circle and sampling 2D to 8D noise, so it costs more with dimension. Its 3D and 4D forms are the plain simplex construction in 6D and 8D rather than OpenSimplex2, low in contrast (typically 0.1 and 0.05), so scale and clamp them or use them as one octave.

## Hashing and random directions

`hash(value, seed)` and `hash(cell, seed)` (an `IVec` or `UVec`) are well-mixed 32-bit hashes for generation, not security. `unit_float(h)` turns one into [0, 1) and `signed_float(h)` into [-1, 1), and `random_unit_vector(Vec3, h)` and `random_in_unit_ball(Vec3, h)` give a direction on the circle or sphere or a point inside it.

## Credits

`simplex_noise` follows OpenSimplex2F by KdotJPG (CC0), with the license text in `stdlib/Extensions/Noise/LICENSE-opensimplex2`, though 1D simplex noise is this module's own since OpenSimplex2 has none. `gradient_noise` follows Ken Perlin's improved noise (SIGGRAPH 2002) and uses that paper's permutation for seed 0, and `cellular` is Worley noise. See [Third-party material](../third-party.md).
