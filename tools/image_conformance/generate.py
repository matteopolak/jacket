#!/usr/bin/env python3
"""Write the Image tests' generated PNG, GIF and ICO cases to `target/image-conformance/`.

Each case is a small file built from the format's description, with the pixels a decoder must return, independently
of the Jai code. `jacket test` runs this before it builds a test that reads `image-conformance/`.

Example: PYTHONPATH=tools python3 tools/image_conformance/generate.py
"""
from image_conformance import gif_cases, ico_cases, png_cases

if __name__ == "__main__":
    png_cases.main()
    gif_cases.main()
    ico_cases.main()
