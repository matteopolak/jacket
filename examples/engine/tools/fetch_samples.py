#!/usr/bin/env python3
"""Downloads a few CC0 glTF sample models for the engine's loader tests and demos.

The models come from KhronosGroup/glTF-Sample-Assets at a pinned commit, from
raw.githubusercontent.com. Every file's sha256 is checked, so a changed or tampered file is
refused. Their README legal sections list each as Creative Commons Zero (public domain):

  SimpleTexture  Marco Hutter    one textured quad (tiny)
  SimpleSkin     Marco Hutter    two joints and an animation (for the skinning code)
  AnimatedCube   UX3D            a textured cube with an animation
  Suzanne        UX3D            Blender's monkey with base colour and metallic-roughness maps

Files go to examples/engine/assets/downloaded/<Model>/ (git-ignored). Run from anywhere:

    python3 examples/engine/tools/fetch_samples.py [--force]

Files already present with the right hash are left alone. Standard library only.
"""

import hashlib
import os
import sys
import urllib.request

COMMIT = "6927e3f720516e33929f0361d564a2c075f4b3d2"
BASE = f"https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/{COMMIT}/Models"

# (path below Models/, sha256). The part before the first slash is the model's name.
FILES = [
    ("SimpleTexture/glTF/SimpleTexture.gltf", "eb3b2eed47c1f487f7256e96fd21c7978b2a7b8f448cea03cb16c13c2ec4a41d"),
    ("SimpleTexture/glTF/SimpleTexture.bin", "39cc33186c54859aa80bbbbea25c774b2e3df99763d3d7cb1c5b7c3f83e4b6b2"),
    ("SimpleTexture/glTF/testTexture.png", "f5ba45490d9a62c2d9112143ba49bff49e25567a51a3523d1c8f7b0ad63cf6f4"),
    ("SimpleSkin/glTF/SimpleSkin.gltf", "8d92e9888340eb98e82a65a1f8b037d9a1d9f09e5fd0b6ba6d40fd93700b3239"),
    ("SimpleSkin/glTF/SimpleSkin_geometry.bin", "35f0ca6bc07976c0aadc163d4737758989cfcc9870a99800004c4478fe698b63"),
    ("SimpleSkin/glTF/SimpleSkin_skinningData.bin", "413bc8a8c0da673df767874e6f05f0b00c9261756a08586b9d555bd5535414b5"),
    ("SimpleSkin/glTF/SimpleSkin_inverseBindMatrices.bin", "5844ab221cd2ad367420a248f6387b46e5f8498604427730a37ee96b4d4ec599"),
    ("SimpleSkin/glTF/SimpleSkin_animation.bin", "ff21b1bc3d0abbe53f7665060ec6c22d873b6e85a7669171a2b6b8ae01c39347"),
    ("AnimatedCube/glTF/AnimatedCube.gltf", "59a3c451a5167b8ac4b59d61d4b94b2b7a215ee827efaed75629677a1217b552"),
    ("AnimatedCube/glTF/AnimatedCube.bin", "82de770fc82b48a77a33bb26abd4d7e75620491b36ddf98e8dca69fa73dd798c"),
    ("AnimatedCube/glTF/AnimatedCube_BaseColor.png", "0750d5a03c1bebc640571e309f66c6e88efbff2ef4c120619466a7014551bb9a"),
    ("Suzanne/glTF/Suzanne.gltf", "7e8ae013010aff530162ef2795cec74c2646019e224af17bcfb691664f0f0aec"),
    ("Suzanne/glTF/Suzanne.bin", "b85c2727aa41318e00673d8892f5879d46fb6e476e280f28ee1febd07602b6b8"),
    ("Suzanne/glTF/Suzanne_BaseColor.png", "1c009f45e53b260ceecd383f2c356ed08b08e05acd4633bcc713213319b2092b"),
    ("Suzanne/glTF/Suzanne_MetallicRoughness.png", "89539cb3e7c7b6c17da3700569b1037e137da860958201f491621e2b9735c6f2"),
]


def sha256_of(data):
    return hashlib.sha256(data).hexdigest()


def destination_root():
    here = os.path.dirname(os.path.abspath(__file__))
    return os.path.join(os.path.dirname(here), "assets", "downloaded")


def main():
    force = "--force" in sys.argv[1:]
    root = destination_root()
    failures = 0
    fetched = 0

    for relative, expected in FILES:
        model, _, rest = relative.partition("/")
        target = os.path.join(root, model, os.path.basename(relative))

        if not force and os.path.exists(target):
            with open(target, "rb") as f:
                if sha256_of(f.read()) == expected:
                    continue

        url = f"{BASE}/{relative}"
        try:
            with urllib.request.urlopen(url, timeout=60) as response:
                data = response.read()
        except Exception as error:  # network, proxy or 404
            print(f"FAILED {relative}: {error}", file=sys.stderr)
            failures += 1
            continue

        actual = sha256_of(data)
        if actual != expected:
            print(f"REFUSED {relative}: sha256 {actual} is not the pinned {expected}", file=sys.stderr)
            failures += 1
            continue

        os.makedirs(os.path.dirname(target), exist_ok=True)
        with open(target, "wb") as f:
            f.write(data)
        fetched += 1
        print(f"ok {relative} ({len(data)} bytes)")

    print(f"{fetched} file(s) downloaded, {len(FILES) - fetched - failures} already present, {failures} failed")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
