# Changing Linear

Notes for changing the code behind [Linear](../../../extensions/linear.md).

## Tests

The tests are in `stdlib/Extensions/Linear/tests/`:

- `scalars.jai` checks the scalar functions against `Math` and `Basic` on random inputs, `with-math.jai` and `with-math-last.jai` call the shared names with both modules imported, and `additions.jai` covers `%`, `recip`, `midpoint`, `move_towards`, `Mat / scalar`, one-number scales, `Quat` `normalize_or` and the rotation-only `look_at`.
- `vectors.jai`, `matrices.jai`, `quaternions.jai`, `affine.jai`, `cameras.jai` and `euler.jai` are translated from glam's own tests; `tests/LICENSE-glam` holds glam's license.
- `padded.jai` runs every `Mat3A` and `Affine3A` operation against the packed type; `gameplay.jai` covers frustums, rotation vectors, `slerp`, Euclidean remainders and 2D placements; `literal-types.jai` checks the types that bare literals get.
- `properties.jai` checks invariants on random inputs, such as `inverse(m) * m` being the identity and Euler angles reading back unchanged.
- `expected-values.jai` compares against values computed in Python: exact fractions for integer matrices, and float64 for rotations, slerp, placements and projections.
- `compile_fail/` checks the messages for mixed element types, bad swizzles and size mismatches.

```sh
jacket test --path stdlib/Extensions/Linear
```

`tools/stdlib_conformance/linear.py` computes the expected values the tests read. It needs only the Python standard library, and `jacket test` runs it into `target/linear-conformance/` before building the tests, so nothing is committed. To write the file by hand:

```sh
PYTHONPATH=tools python3 tools/stdlib_conformance/linear.py
```
