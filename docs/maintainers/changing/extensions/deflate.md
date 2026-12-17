# Changing Deflate

Notes for changing the code behind [Deflate](../../../extensions/deflate.md).

- Encoder tuning: `settings_for`, `BLOCK_TOKENS`, `WINDOW`. Judge ratio and speed on a real corpus, not only generated inputs.
- New container or option: `stream.jai` and the head and tail of `compress`. The public API lives only in `module.jai`, because fuzz discovery reads it.
- `.MESSAGE`: it shares the ordinary encoder and block decoder, so change `compress_blocks`, `inflate_blocks` and `module.jai`. `tests/sync.jai` covers history, boundaries and output limits.
- Decoder tables: an entry is `kind | value << 16 | codelen << 5 | total_bits`. Keep every index the `#no_abc` loop uses inside the table, and keep `FAST_OUTPUT_ROOM` at least as large as the longest write of `copy_match`.
- `cast(T) x << n` shifts in `x`'s type before casting. Parenthesize.
- `deflate_benches` emits one procedure per generated input and operation; extend that matrix for new workloads. Decompression cases prepare compressed input and scratch storage before the `for b` loop. Both native stb reference operations are separate cases.
- Tests: `tests/roundtrip.jai`, `vectors.jai`, `malformed.jai`, `limits.jai`, `conformance.jai`, and `stb.jai` (native only). `conformance.jai` inflates streams whose outcome another implementation decided: the `inf` cases of zlib's coverage test (v1.3.1), Go's `compress/flate` test streams, and streams that Python's zlib makes and damages (every block type, gzip headers and member runs, bad checksums, cut and trailing data). It checks that each is accepted with the same length, CRC-32 and Adler-32, or rejected with the same kind of error. `tools/deflate_conformance/fetch.py` pins the sources and writes the cases; `jacket test` runs it when they are missing. `#no_abc` code does not trap out-of-bounds reads in the interpreter, so after touching the fast loop also run natively with `-sanitize address`.
- Fuzz: `PYTHONPATH=tools python3 tools/fuzz/stdlib_fuzz.py Extensions/Deflate --count 500`.
