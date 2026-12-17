# Changing Noise

Notes for changing the code behind [Noise](../../../extensions/noise.md).

## Tests

The tests are in `stdlib/Extensions/Noise/tests/`:

- `reference.jai` compares against values computed in Python by `tools/stdlib_conformance/noise.py`: seed-0 gradient noise against improved noise implemented in Python from the method in Ken Perlin's paper "Improving Noise" (SIGGRAPH 2002), not ported from the Java listing on his page, which has no license, simplex noise and its orientations against a port of KdotJPG's OpenSimplex2 (CC0) for several seeds, and seeded gradient, value, 1D and tiled simplex, cellular (2D to 4D, found by a search wide enough to be exact) and hash results from the definitions in the module header.
- `properties.jai` and `fractal.jai` check ranges, determinism, tiling seams, continuity, warp bounds and octave layering on random inputs, and that `cellular` agrees with a brute-force search over a wider block of cells for every distance, jitter and dimension.
- `hash.jai` checks the hash and the random directions.

```sh
jacket test --path stdlib/Extensions/Noise
```

The generator needs only the Python standard library. `jacket test` runs it into `target/noise-conformance/` before building the tests, so the data is not committed. To write the file by hand:

```sh
PYTHONPATH=tools python3 tools/stdlib_conformance/noise.py
```

`simplex_gradients.jai` holds the gradient tables of OpenSimplex2F, with its CC0 attribution.
