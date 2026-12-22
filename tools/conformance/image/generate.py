#!/usr/bin/env python3
"""Write the Image tests' generated PNG, GIF and ICO cases to `target/image-conformance/`.

Each case is a small file built from the format's description, with the pixels a decoder must return, independently
of the Jai code. The Image tests insert the written `png_cases.jai`, `gif_cases.jai` and `ico_cases.jai` at compile
time (`#insert #run read_entire_file(...)`); the files are not committed.

Example: python3 tools/conformance/image/generate.py

## Corpus run

`tools/portable/image_conformance/run.py` runs the pinned public image corpora and independent encoder checks:

```sh
python3 -m venv target/image-venv
. target/image-venv/bin/activate
python3 -m pip install --only-binary=:all: -r tools/portable/image_conformance/requirements.txt
python3 tools/portable/image_conformance/run.py --jaic target/debug/jaic --output target/image-corpus-run
```
The default modes are `native-asan`, `native-o2` and `wasi-o2` (Node WASI); `--modes` runs a subset and proves only the modes it names. `--expected-source SHA` requires a clean checkout at that commit. Each corpus is pinned in `tools/portable/image_conformance/manifest.json` (`jpeg/manifest.json` for JPEG); downloads go through `toolkit.download` and are checked before use. The JPEG runner (`tools/portable/image_conformance/jpeg/run.py`, see its README) compares against a libjpeg-turbo reference built from pinned source with a maximum channel error of 2 and a mean absolute error of 0.5. The manual-only `image-conformance` job of `.github/workflows/ci.yml` runs it on Linux.

## Limits the cases rely on

The default raster cap of `Extensions/Image` is `DEFAULT_MAX_PIXELS` (`1 << 26`); an ICO entry is at most 256x256.

## JPEG decode benchmark

`stdlib/Extensions/Image/benches/jpeg_bench.jai` compares complete decode, allocation and free work against the pinned stb build. Build the native providers first.

```sh
jacket bench --path stdlib/Extensions/Image jpeg_
```
Each decoder/input pair is a separate `@bench`; filter by name to select a shape.
"""
import sys
from pathlib import Path

sys.path.insert(1, str(next(p / "tools" for p in Path(__file__).resolve().parents if (p / "tools" / "toolkit").is_dir())))
from conformance.image import gif_cases, ico_cases, png_cases

if __name__ == "__main__":
    png_cases.main()
    gif_cases.main()
    ico_cases.main()
