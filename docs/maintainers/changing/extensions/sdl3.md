# Changing SDL3

Notes for changing the code behind [SDL3](../../../extensions/sdl3.md).

- Upgrade SDL: change the `sdl3` pin in `tools/bindings/sources.json`, the version the smoke tests expect (`run_sdl3.py`) and any macro wrapper in `macros.c` the new headers need, then regenerate.
- Regenerate, on a Mac with `mingw-w64` and the staged LLVM (see [C library bindings](../../tools/native-bindings.md)): `PYTHONPATH=tools python3 tools/bindings/generator/generate.py --module SDL3`. It writes `declarations.jai`, `tools/native_libs/sdl3/inline.c`, `NOTICES.txt` (the licence comment each header starts with) and `THIRD-PARTY-NOTICES.txt` (those of the library's own sources). `--check` fails on a stale file.
- New macro wrapper: add it to `macros.c` and regenerate.
- Tests: `PYTHONPATH=tools python3 tools/bindings/run_sdl3.py` and `python3 tools/run_tests.py -p 'test_sdl*.py'`. CI's `sdl3` job builds the libraries per platform.
