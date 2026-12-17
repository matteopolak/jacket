# Changing Pack

Notes for changing the code behind [Pack](../../../extensions/pack.md).

## Tests

The tests are in `stdlib/Extensions/Pack/tests/`:

- `conformance.jai` compares against values computed in Python by `tools/conformance/pack/generate.py`: all 65,536 half patterns decoded and thousands of float32 values encoded (including every kind of tie) against `struct`'s IEEE binary16 codec, every R11G11B10F code and encodings of random values, ties, overflow and denormals in exact rational arithmetic, and RGB9E5 by the shared-exponent algorithm in exact rational arithmetic.
- `properties.jai` checks error bounds on random inputs (normalized integers, octahedral directions, quaternions, the color words), exact round trips of every integer, and the bit packer's layout and round trips.

```sh
jacket test --path stdlib/Extensions/Pack
```

The generator needs only the Python standard library. `jacket test` runs it before building the tests when the file `target/pack-conformance/expected.jai` is missing, so the values are not committed. To rebuild them after changing the cases:

```sh
PYTHONPATH=tools python3 tools/conformance/pack/generate.py
```
