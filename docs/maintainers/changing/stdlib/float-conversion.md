# Changing Float conversion in Basic

Notes for changing the code behind [Float conversion in Basic](../../../stdlib/float-conversion.md).

## Making a change

- **Fast formatting path.** `fast_float_text` must return exactly what `portable_float` returns, or decline. Compare over many bit patterns and every `trailing_width` from -1 to 30 in each mode, for `float64` and `float32`. Cover random bits, typical magnitudes, exact ties like `k / 2^j`, subnormals, and values near `2^53` and `2^64`.
- **Limits.** Raising them needs wider arithmetic. `FIVE_POWERS` stops at `5^27` because `m * 5^27` must stay under 2^117, and the limit table stops at `10^19`.
- **Formatting must not call the parser.** Everything `print` reaches is compiled into every program that prints. Check shortest output against format-then-parse.
- **`powers-of-five.jai`** is generated. Edit `tools/generators/generate_float_powers.py` and rerun it. The fast path relies on every entry being a lower bound. A table rounded another way needs a new rejection test.
- **Published data.** `tests/float-conformance.jai` (native runs) parses every line of the small files of the parse-number-fxx-test-data corpus as `float` and `float64`, and checks `.SHORTEST` printing and the parse of its text against exact shortest digits for 19,000 bit patterns (edge cases and seeded random ones; float64 vectors are also checked against Python's `repr`). `PYTHONPATH=tools python3 tools/conformance/float/fetch.py --full` adds the 230 MB of large files, of which the test reads every 64th line, or all of them (about five million) with `JACKET_FLOAT_FULL=1` set. The interpreter runs the same checks through `tests/float-conformance-sample.jai`, which keeps the first 8 lines and then a fixed share of each case class (value kind of the `float` and `float64` bits, significant digit count and exponent for parsing; width, exponent third and digit count for shortest printing), so every path the corpus reaches is still run; `JACKET_FLOAT_FULL=1` makes it check every line.
- **Parsing changes.** Compare against the big-integer path and an independent implementation (Python's `float()` and `fractions.Fraction`). Cover random bit patterns at every precision, midpoints between adjacent floats and their 17-21 digit truncations, subnormal and overflow edges, and malformed text.
- **Tests.** Edge cases live in `stdlib/Basic/tests/format-floats.jai`, `float-parsing.jai` and `float-roundtrip.jai`.

## What it relies on

`multiply_64bits_with_overflow` (`integer128.jai`). Nothing outside Basic.
