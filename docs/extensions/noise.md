# Noise

`#import "Extensions/Noise"` provides seeded, deterministic noise for terrain, clouds, textures and random placement: gradient (Perlin), simplex, value and cellular noise, fractal layering, domain warping, tileable forms and a cheap integer hash. Points are `Vec2`, `Vec3` or `Vec4` from `Extensions/Linear`. The module header comment is a tutorial with a worked terrain example; this page lists what is in it and how it is tested.

```jai
#import "Extensions/Linear";
#import "Extensions/Noise";

n := make_noise(2024);
p := Vec2.{ 12.5, 40.25 } * 0.03;
height := fbm(*n, warp(*n, p, 0.4), .{ octaves = 5 }, .SIMPLEX) * 0.5 + 0.5;   // 0 to 1
```

## The noise source

`make_noise(seed)` returns a `Noise`, the lookup tables of one seed: about 4 KB with no owned memory. Pass a pointer to every call. The same seed gives the same values on every machine, in the interpreter and in compiled code. Seed 0 is Ken Perlin's reference table for gradient noise.

## Kinds of noise

| Procedure | Dimensions | Range | Looks like |
| --- | --- | --- | --- |
| `gradient_noise` | 1 to 4 | [-1, 1] | soft hills; 0 at every whole-number point; slight axis grain |
| `simplex_noise` | 1 to 4 | [-1, 1] | like gradient noise without axis grain |
| `value_noise` | 1 to 4 | [-1, 1] | blobs between random lattice values; visibly gridded |
| `cellular` | 2 to 4 | distances | cells; returns a `Cellular` with `f1`, `f2` and `id` |

`cellular(*n, p, distance, jitter)` finds the nearest and second nearest of one random feature point per cell. `f1` is the distance to the nearest point (bubbles), `f2 - f1` is zero on cell borders (cracks, scales), and `id` is a hash of the nearest cell for a stable random value per cell. `Cell_Distance` is `EUCLIDEAN`, `SQUARED`, `MANHATTAN` or `CHEBYSHEV`. `jitter` from 0 to 1 sets how far a point may stray from its cell center. `f1` and `f2` are exact for every jitter and distance: the search covers the cell and its neighbours, then wider rings of cells for as long as one could hold a closer point, skipping cells that cannot.

## Simplex orientations

`simplex_noise(*n, p, orientation)` takes a `Simplex_Orientation`. `CLASSIC` is the default. The `IMPROVE_` orientations rotate the lattice so the axes you sample across look the same in every direction, and the rest of the axes are the odd one out:

| Dimension | Orientations | Use |
| --- | --- | --- |
| 2D | `IMPROVE_X` | stepping along x in the inner loop |
| 3D | `IMPROVE_XY`, `IMPROVE_XZ` | terrain seen from above (z is height or time), or with y up |
| 4D | `IMPROVE_XYZ`, `IMPROVE_XYZ_XY`, `IMPROVE_XYZ_XZ`, `IMPROVE_XY_ZW` | animated 3D volumes (w is time), or two planes that both look even |

An orientation that does not exist for the dimension is an error. The transforms are those of the published OpenSimplex2 source.

## Fractals and warping

`fbm`, `ridged` and `turbulence` sum octaves of one noise `kind` (`.GRADIENT`, `.SIMPLEX` or `.VALUE`):

| Procedure | Range | Use |
| --- | --- | --- |
| `fbm` | [-1, 1] | rolling terrain, clouds |
| `ridged` | [0, 1] | sharp mountain ridges |
| `turbulence` | [0, 1] | billowing clouds, fire |

`Fractal` sets `octaves` (default 4), `lacunarity` (the frequency step between octaves, default 2) and `gain` (the weight step, default 0.5). The sum is divided by the total weight, so more octaves never raise the range. Frequency and octaves are separate controls: scaling coordinates changes the size of features, adding octaves adds finer detail.

`warp(*n, p, strength)` moves `p` by noise: each axis by a different `fbm` sample, by at most `strength`. Sampling at the warped point folds and twists the result. `sample_noise(*n, p, kind)` samples one octave of a kind chosen at run time.

## Tiling

`gradient_noise_tiled`, `value_noise_tiled`, `cellular_tiled`, `simplex_noise_tiled` and `fbm_tiled`, `ridged_tiled`, `turbulence_tiled` repeat every `period` whole cells. Sample a texture over coordinates from 0 to `period` and it wraps without a seam. `simplex_noise_tiled` takes its periods in the units of the point, in 1D to 4D: it winds each axis onto a circle and samples 2D, 4D, 6D or 8D noise, so it costs more with the dimension, and its 3D and 4D values are low in contrast (typically 0.1 and 0.05). In a tiled `fbm`, every octave's period scales with its frequency, so `lacunarity` is rounded to a whole number.

## Hashing and random directions

- `hash(value, seed)` and `hash(cell, seed)` (an `IVec` or `UVec`) are well-mixed 32-bit hashes. They are for generation, not security.
- `unit_float(h)` is a number in [0, 1) and `signed_float(h)` one in [-1, 1) from a hash.
- `random_unit_vector(Vec3, h)` is a direction on the unit circle or sphere, and `random_in_unit_ball(Vec3, h)` a point inside it.

## Pitfalls

- Gradient noise is 0 at every integer coordinate, so pixel indices sampled directly give a flat image. Scale coordinates so a cell spans many samples.
- Points are `float32`. Beyond a few thousand cells from the origin the sample spacing gets coarse, and coordinates beyond about 1e9 are clamped.
- Tiled 3D and 4D simplex noise has low contrast: scale and clamp it, or use it as one octave.

## Tests

The tests are in `stdlib/Extensions/Noise/tests/`:

- `reference.jai` compares against values computed in Python by `tools/generators/generate_noise_expected.py`: seed-0 gradient noise against improved noise implemented in Python from the method in Ken Perlin's paper "Improving Noise" (SIGGRAPH 2002), not ported from the Java listing on his page, which has no license, simplex noise and its orientations against a port of KdotJPG's OpenSimplex2 (CC0) for several seeds, and seeded gradient, value, 1D and tiled simplex, cellular (2D to 4D, found by a search wide enough to be exact) and hash results from the definitions in the module header.
- `properties.jai` and `fractal.jai` check ranges, determinism, tiling seams, continuity, warp bounds and octave layering on random inputs, and that `cellular` agrees with a brute-force search over a wider block of cells for every distance, jitter and dimension.
- `hash.jai` checks the hash and the random directions.

```sh
jacket test --path stdlib/Extensions/Noise
```

The generator needs only the Python standard library. After changing the cases, regenerate the data file:

```sh
PYTHONPATH=tools python3 tools/generators/generate_noise_expected.py --formatter path/to/jaifmt
```

`generate_noise_expected.py --check` fails when the committed file differs. `simplex_gradients.jai` holds the gradient tables of OpenSimplex2F, with its CC0 attribution.

## Limits

- Tiled 3D and 4D simplex noise is not OpenSimplex2: it is the plain simplex construction in 6D and 8D, so its look differs from the untiled form and its contrast is low.
- 1D simplex noise is this module's own definition: OpenSimplex2 has no 1D form.

## Credits

`simplex_noise` is after OpenSimplex2F by KdotJPG (CC0), whose license text is `stdlib/Extensions/Noise/LICENSE-opensimplex2`. `gradient_noise` follows Ken Perlin's improved noise (SIGGRAPH 2002) and uses the permutation from that paper for seed 0. `cellular` is Worley noise. See [Third-party material](../third-party.md) for every credit in the repository.
