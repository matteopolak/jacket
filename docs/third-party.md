# Third-party material

Every piece of work in this repository that comes from another project, with its license and where its notice lives. [License](license.md) covers the terms of the repository itself.

A **copied** item carries the upstream license text beside it. A **translated** item is a test suite or data set rewritten for Jai; it carries the license text and a header line naming the source. A **modelled** item is an API that closely follows another project; it gets a credit in the module header and docs page, and the license text when the shape is close (jiff, glam). A **bundled** item ships in a release archive, with its license under `licenses/` or in the folder that holds it. A **fetched** item is downloaded for tests or builds and is never committed or redistributed.

Algorithms and file formats that are published openly (RFCs, papers, the Unicode and glTF specifications) need no license and are credited where the code uses them.

## Copied and bundled

| What | Where | Upstream | License | Why |
| --- | --- | --- | --- | --- |
| SDL controller mappings | `stdlib/Gamepad/SDL_Input_Map/database.jai` | SDL | zlib (header kept in the file) | Copied data table |
| Noto Sans | `stdlib/internal/fonts/` (`OFL.txt`) | Noto Project Authors | SIL Open Font License 1.1 | Bundled font |
| Unicode data | `stdlib/Extensions/Unicode/LICENSE.txt`, `Regex/LICENSE-unicode.txt`, `Postgres/LICENSE-unicode.txt` | Unicode, Inc. | Unicode License v3 | Tables generated from the Unicode Character Database |
| Lucide icons | `crates/jacket/src/doc/site/assets/icons.svg`, `site.css` | lucide-static 0.468.0 | ISC (notice in `icons.svg`) | Copied icons in the docs site |
| Colour themes | `stdlib/Extensions/UI/themes/` (`<theme>.LICENSE` beside each file) | catppuccin/palette (07d02aa1), dracula/visual-studio-code (b50e62e3), nordtheme/nord (1cef7160), gruvbox-community/gruvbox (180ad859), tokyo-night/tokyo-night-vscode-theme (7c0f11ea), Binaryify/OneDark-Pro (c2f18e25), altercation/solarized (62f656a0) | MIT | Each theme's palette, mapped to the theme roles by `tools/generators/gen_themes.py` |
| Native libraries | `tools/bindings/sources.json` | stb, pl_mpeg, mimalloc, rpmalloc (1.4 and 2.0), xxHash, lz4, mbedtls, meshoptimizer, meow_hash, FreeType, HarfBuzz, Dear ImGui, MojoShader, wgpu-native, each at a pinned revision | Each project's own, copied to `licenses/<name>/` in every archive | Built or downloaded at release time and shipped in `native-libs/`; `licenses/wgpu-native/THIRD_PARTY_RUST.txt` holds the notices of wgpu-native's Rust crates |
| LLVM | `libjaic_backend` | llvm/llvm-project, the version in `.github/pins.json` | Apache-2.0 WITH LLVM-exception | Code generation; the licence is in `licenses/llvm/` |
| Zstandard | `libjaic_backend` | facebook/zstd | BSD 3-Clause (or GPL-2.0, not used) | Linked into LLVM; the licence is in `licenses/zstd/` |
| Meow hash | `stdlib/internal/hash/meow/`, `stdlib/Extensions/Digest/` (`LICENSE-meow_hash`) | cmuratori/meow_hash, commit aeb07a2e | zlib | Hash logic adapted from the C source; test vectors are output of that source |
| webgpu-headers | `stdlib/Extensions/WebGPU/` (`LICENSE-webgpu-headers`) | webgpu-native/webgpu-headers, commit 673658bc | BSD 3-Clause | `generated.jai` is generated from its `webgpu.yml` |
| metal-cpp | `bindings/<platform>/Extensions/Bindings/Metal/` in every archive (`LICENSE.txt`) | apple/metal-cpp, the version in `tools/bindings/recipes/metal.toml` | Apache-2.0 | Declarations and their comments generated from its headers |
| Arm A64 encodings | `crates/jaic-isa/src/a64/` (`LICENSE-AARCHMRS`) | Arm's AARCHMRS A-profile data, 2026-09 | BSD 3-Clause, [below](#arm-aarchmrs) | `codes.rs` is generated from it by `tools/generators/gen_a64_isa.py` |
| io_uring ABI | `stdlib/Extensions/Io_Uring/bindings.jai` | Linux `io_uring.h`, v7.0 | (GPL-2.0 WITH Linux-syscall-note) OR MIT, used under MIT | Constants and struct layouts generated from the header |

### Libraries jacket builds

Each recipe in `tools/bindings/recipes/` builds a library from its upstream source. The default versions are built at release time and shipped in `bindings/`. Each folder there holds its licence files and, where the sources keep notices in comments, `THIRD-PARTY-NOTICES.txt`.

| Recipe | Upstream | License |
| --- | --- | --- |
| `assimp` | assimp/assimp, with zlib, rapidjson, pugixml and others | BSD 3-Clause, with MIT, zlib and Boost parts |
| `basis-universal` | BinomialLLC/basis_universal, with zstd | Apache-2.0, with BSD and MIT parts |
| `box2d` | erincatto/box2d | zlib |
| `box3d` | erincatto/box3d | MIT |
| `cgltf` | jkuhlmann/cgltf | MIT |
| `curl` | curl/curl (declarations alone) | curl (MIT-like) |
| `dxc` | microsoft/DirectXShaderCompiler (declarations alone) | University of Illinois/NCSA |
| `enet` | lsalzman/enet | MIT |
| `evdev` | libevdev/libevdev (declarations alone) | MIT |
| `freetype` | freetype/freetype | FreeType License (or GPL-2.0, used under the FreeType License) |
| `gamenetworkingsockets` | ValveSoftware/GameNetworkingSockets, with protobuf | BSD 3-Clause |
| `gl` | KhronosGroup/OpenGL-Registry, with KhronosGroup/EGL-Registry and NVIDIA/libglvnd (declarations alone) | MIT |
| `glfw` | glfw/glfw | zlib |
| `harfbuzz` | harfbuzz/harfbuzz | Old MIT |
| `imgui` | ocornut/imgui | MIT |
| `jolt` | jrouwe/JoltPhysics, with amerkoleci/joltc | MIT |
| `ktx` | KhronosGroup/KTX-Software, with Basis Universal, astc-encoder, dfdutils, zstd and the Vulkan headers | Apache-2.0, with BSD, MIT and public-domain parts |
| `lua` | lua.org | MIT |
| `lz4` | lz4/lz4 | BSD 2-Clause |
| `mbedtls` | Mbed-TLS/mbedtls | Apache-2.0 (or GPL-2.0, not used) |
| `meshoptimizer` | zeux/meshoptimizer | MIT |
| `mimalloc` | microsoft/mimalloc | MIT |
| `miniaudio` | mackron/miniaudio | public domain or MIT-0 |
| `mojoshader` | icculus/mojoshader | zlib |
| `ogg` | xiph/ogg | BSD 3-Clause |
| `openxr` | KhronosGroup/OpenXR-SDK, with jsoncpp | Apache-2.0 or MIT, with jsoncpp (MIT or public domain) |
| `opus` | xiph/opus | BSD 3-Clause |
| `ozz-animation` | guillaumeblanc/ozz-animation | MIT |
| `pl_mpeg` | phoboslab/pl_mpeg | MIT |
| `raygui` | raysan5/raygui | zlib |
| `raylib` | raysan5/raylib, with the code of its `src/external`, GLFW among it | zlib, with MIT and public-domain parts |
| `recast` | recastnavigation/recastnavigation | zlib |
| `renderdoc` | baldurk/renderdoc, its application header | MIT |
| `rpmalloc2` | mjansson/rpmalloc | public domain or MIT |
| `sdl2` | libsdl-org/SDL, release 2 | zlib, with BSD, MIT, fdlibm, Khronos (MIT or Apache-2.0) and Mesa (MIT) parts |
| `sdl3` | libsdl-org/SDL | zlib, with BSD, MIT, fdlibm, Khronos (MIT or Apache-2.0), Mesa (MIT) and OpenVR (BSD 3-Clause) parts |
| `sdl3-image` | libsdl-org/SDL_image, with stb_image, nanosvg, qoi, tiny_jpeg and webmproject/libwebp | zlib, with MIT, zlib and public-domain parts, and BSD 3-Clause |
| `sdl3-mixer` | libsdl-org/SDL_mixer, with dr_libs, TiMidity, xiph/opusfile, dbry/WavPack and libxmp/libxmp (lite) | zlib, with MIT or public-domain parts, TiMidity (Artistic License), BSD 3-Clause, and MIT for libxmp |
| `sdl3-ttf` | libsdl-org/SDL_ttf, and sammycage/plutosvg and plutovg (with parts of FreeType and stb) | zlib, and MIT and the FreeType License for plutovg |
| `sokol` | floooh/sokol | zlib |
| `spirv-cross` | KhronosGroup/SPIRV-Cross | Apache-2.0 or MIT, with MIT Khronos headers |
| `spirv-reflect` | KhronosGroup/SPIRV-Reflect | Apache-2.0, with an MIT header |
| `sqlite` | sqlite.org | public domain |
| `stb_image_resize` | nothings/stb | MIT or public domain |
| `stb_image_write` | nothings/stb | MIT or public domain |
| `stb_image` | nothings/stb | MIT or public domain |
| `stb_vorbis` | nothings/stb | MIT or public domain |
| `stb` | nothings/stb | MIT or public domain |
| `steam-audio` | ValveSoftware/steam-audio, with PFFFT, libmysofa, zlib and FlatBuffers | Apache-2.0, with BSD, zlib and MIT parts |
| `tracy` | wolfpld/tracy | BSD 3-Clause, with BSD, MIT and public-domain parts |
| `ufbx` | ufbx/ufbx | MIT or public domain |
| `vma` | GPUOpen-LibrariesAndSDKs/VulkanMemoryAllocator | MIT |
| `vorbis` | xiph/vorbis | BSD 3-Clause |
| `vulkan` | KhronosGroup/Vulkan-Headers (declarations alone) | Apache-2.0 or MIT |
| `webgpu` | gfx-rs/wgpu-native, as its project publishes it | MIT or Apache-2.0, with its Rust crates' licenses in `THIRD-PARTY-RUST.txt` |
| `x11` | libX11 of the X.Org project, with its xorgproto and NVIDIA/libglvnd (declarations alone) | MIT, X11 and other MIT-like licenses |
| `xxhash` | Cyan4973/xxHash | BSD 2-Clause |
| `zstd` | facebook/zstd | BSD 3-Clause (or GPL-2.0, used under BSD), with an MIT part |

## Arm AARCHMRS

The arm64 `#asm` instruction encodings compiled into the tools come from this data.

```text
Copyright (c) 2010-2026 Arm Limited or its affiliates. All rights reserved.
This document is Non-Confidential and licensed under the BSD 3-clause license.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the
following conditions are met:
1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following
   disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following
   disclaimer in the documentation and/or other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote
   products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY,
WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Translated tests and data

| What | Where | Upstream | License | Why |
| --- | --- | --- | --- | --- |
| JSONTestSuite | fetched into `target/json-conformance/` (`tools/test-data.toml`) | nst/JSONTestSuite, commit 1ef36fa0 | MIT | The `test_parsing` cases, not committed |
| llhttp fixtures | fetched into `target/llhttp-conformance/` (`tools/test-data.toml`) | nodejs/llhttp, commit 69936dbc | MIT | The request and response cases, converted to Jai on fetch, not committed |
| vte parser tests | `stdlib/Extensions/Vt/tests/conformance.jai` (license in the file header) | alacritty/vte, commit 89c9c22f | MIT | The 34 named parser tests as a data port |
| PostgreSQL behaviour | `stdlib/Extensions/Postgres/tests/conformance/` (`COPYRIGHT.postgresql`) | PostgreSQL | PostgreSQL License | A psql stand-in and expected output captured from psql |
| Regex reference results | `target/regex-differential/differential_cases.jai` (generated when the tests run) | rust-lang/regex 1.13.1 | MIT OR Apache-2.0 | Generated by running the crate over random patterns |
| UTF-8 stress test | `stdlib/Extensions/Text/tests/fixtures/utf8/` (`LICENSE-UTF-8-test`, `SOURCE.txt`) | Markus Kuhn, `UTF-8-test.txt`, 2015-08-28 | CC BY 4.0 (stated in the file) | Test input, unchanged; its cases are written by `tools/conformance/utf8/fetch.py` |
| Meow vectors | `stdlib/Basic/tests/fixtures/`, `stdlib/meow_hash/tests/fixtures/` | cmuratori/meow_hash | zlib | Generated by running its C source |
| JPEG reference decodes | `target/image-conformance/jpeg/` (made by `tools/conformance/image/generate_jpeg.py`) | libjpeg-turbo `cjpeg` and `djpeg`, built from the commit in `tools/test-data.toml` | The inputs are synthetic; nothing is committed | Generated when tests run |
| Time examples | `stdlib/Extensions/Time/tests/civil.jai` | jiff documentation | Unlicense OR MIT (`stdlib/Extensions/Time/LICENSE-jiff-MIT`) | A few examples adapted |
| TOML tests | `tools/stdlib/toml/` (`LICENSE-toml-test`, `LICENSE-toml-jai`) | toml-lang/toml-test v2.2.0; sjorsdonkers/toml-jai | MIT | Runner and comparison adapters; the suites are fetched |

## Modelled APIs and algorithms

| What | Where | Upstream | License | Why |
| --- | --- | --- | --- | --- |
| Time | `stdlib/Extensions/Time/` (`LICENSE-jiff-MIT`, `LICENSE-jiff-UNLICENSE`) | BurntSushi/jiff, commit cc6b064d | Unlicense OR MIT | Types, names and behaviour follow jiff |
| Json | `stdlib/Extensions/Json/` | serde, serde_json | MIT OR Apache-2.0 | Attribute names and encoding rules follow serde_json |
| Regex | `stdlib/Extensions/Regex/` | rust-lang/regex | MIT OR Apache-2.0 | Syntax and matching rules follow the crate |
| Text (search) | `stdlib/Extensions/Text/` | memchr crate; Crochemore and Perrin's Two-Way | Unlicense OR MIT; the algorithm is published | The job of memchr and memmem |
| Hash_Map | `stdlib/Extensions/Hash_Map/` | Abseil SwissTable; hashbrown | Apache-2.0; MIT OR Apache-2.0 | Sixteen-slot probing |
| Tlsf | `stdlib/Extensions/Allocators/` (`tlsf.jai`) | Masmano, Ripoll, Crespo and Real, 2004 | A published algorithm | The two-level segregated fit design |
| Number text | `stdlib/Extensions/Json/number.jai`, `pow5.jai`, `pow10.jai`, `stdlib/Basic/` | Lemire (Eisel-Lemire, fast_float); Giulietti (Schubfach) | Published algorithms; tables built by their recipes | Float parsing and shortest printing |
| Random and hashes | `stdlib/internal/random/`, `stdlib/md5/md5.jai`, `stdlib/internal/crypto/`, `stdlib/Extensions/Digest/` | PCG (O'Neill); RFC 1321; FIPS 180 | Published algorithms | Standard algorithms and constants |
| Protocol tables | `stdlib/Extensions/Http/hpack_huffman.jai`, `stdlib/Extensions/Deflate/tables.jai` | RFC 7541 appendix B; RFC 1951 | IETF standards | Code and block tables |

## Game libraries

| What | Where | Upstream | License | Why |
| --- | --- | --- | --- | --- |
| Linear | `stdlib/Extensions/Linear/` (`LICENSE-glam-MIT`, `LICENSE-glam-APACHE`) | bitshifter/glam-rs, commit 26f184cb | MIT OR Apache-2.0 | Types, names and conventions follow glam |
| Linear tests | `stdlib/Extensions/Linear/tests/` (`vectors`, `matrices`, `quaternions`, `affine`, `cameras`, `euler`) | glam's tests | MIT OR Apache-2.0 | Translated tests |
| Color | `stdlib/Extensions/Color/` (`LICENSE-oklab`) | Bjorn Ottosson, Oklab | MIT (also public domain) | Oklab and Oklch conversions |
| Color tests | `stdlib/Extensions/Color/tests/` (`LICENSE-web-platform-tests`, `LICENSE-w3c-css-color`) | web-platform-tests `css/css-color`; CSS Color Module Level 4 sample code | BSD 3-Clause; W3C Software and Document License | Translated cases and sample code |
| Ease | `stdlib/Extensions/Ease/` (`LICENSE-penner`) | Robert Penner's easing equations | MIT and 3-Clause BSD | The standard curves |
| Ease tests | `stdlib/Extensions/Ease/tests/` (`LICENSE-web-platform-tests`) | web-platform-tests `css/css-easing` | BSD 3-Clause | Translated cases and reference bezier |
| Noise | `stdlib/Extensions/Noise/` (`LICENSE-opensimplex2`) | KdotJPG/OpenSimplex2, commit 4cd120d3 | CC0 | Simplex noise and its gradient tables |
| Perlin noise | `stdlib/Extensions/Noise/gradient.jai`, `tools/conformance/stdlib/noise.py` | Ken Perlin, `ImprovedNoise.java` (2002) | Published with a copyright line and no license | Seed 0 uses the 256-number permutation listed there; the expected-value generator is written from the SIGGRAPH 2002 paper, not ported |
| Geometry | `stdlib/Extensions/Geometry/` | Ericson, *Real-Time Collision Detection*; Moller-Trumbore; Arvo | Published algorithms | Closest point on a triangle, segment-triangle test, transformed boxes |
| Geometry tests | `stdlib/Extensions/Geometry/tests/threejs.jai` (`three.js-LICENSE`) | mrdoob/three.js `test/unit/src/math`, commit 8c808ac8 | MIT | Translated tests |
| Spatial | `stdlib/Extensions/Spatial/bvh.jai` (`LICENSE-box2d`) | Box2D dynamic tree, erincatto/box2d, commit 178495ba | MIT | Insertion cost, sibling choice and rotations follow its design |
| Gltf | `stdlib/Extensions/Gltf/` | Khronos Group, glTF 2.0 | A published format; sample models are fetched, not committed | Structures and names follow the specification |
| Pack | `stdlib/Extensions/Pack/` | IEEE 754 binary16; Vulkan, OpenGL and Direct3D format definitions | Published formats | Bit layouts; expected values come from Python |

The Noise, Ease, Color, Geometry and Pack tests compare against values generated by `tools/generators/` scripts that implement the published definitions again in Python.

## Fetched for tests and builds, not committed

The pins of the test data are in `tools/test-data.toml`; Test data says how they are fetched and kept current.

These are downloaded from a pinned revision into `target/` or a cache, checked against a hash, and never redistributed.

| What | Fetched by | Upstream | License |
| --- | --- | --- | --- |
| ZIP and TAR fixtures | `tools/conformance/archive/fetch.py` | golang/go, go1.23.0 | BSD 3-Clause |
| csv-spectrum | `tools/conformance/csv/fetch.py` | maxogden/csv-spectrum | BSD 2-Clause (declared in its `package.json`) |
| glTF sample models and validator | `tools/conformance/gltf/fetch.py` | KhronosGroup | Per asset; checked per model |
| TZif data | `tools/conformance/time/fetch.py` | The tzdata wheel (IANA time zone data) | Wheel Apache-2.0; the zone data is public domain |
| Float parsing corpus | `tools/conformance/float/fetch.py` | nigeltao/parse-number-fxx-test-data | Apache-2.0; the files list the projects they were extracted from |
| Inflate cases | `tools/conformance/deflate/fetch.py` | madler/zlib, `test/infcover.c`, v1.3.1; golang/go compress/flate test data | zlib license; BSD 3-Clause |
| SHA test vectors | `tools/conformance/digest/fetch.py` | NIST CAVP `shabytetestvectors.zip` | Work of the US government |
| MPEG-1 clip | `tools/conformance/pl_mpeg/fetch.py` | `mpeg1/full_pel.m1v` of the FFmpeg FATE sample suite | The suite states no license |
| CRC catalogue | `tools/conformance/digest/fetch.py` | akhilles/crc-catalog, the reveng CRC catalogue's entries (parameters and check values only) | MIT or Apache-2.0 |
| xxHash sanity vectors | `tools/conformance/digest/fetch.py` | Cyan4973/xxHash, `tests/sanity_test_vectors.h`, v0.8.3 | The repository's `LICENSE` (kept with the data) |
| UUID and time text examples | `tools/conformance/uuid/fetch.py`, `tools/conformance/time/text_suite.py`; the RFC texts are in `stdlib/Extensions/Uuid/tests/fixtures/rfc9562/` and `stdlib/Extensions/Time/tests/fixtures/rfc3339/` (`SOURCE.txt`) | RFC 9562 and RFC 3339, unchanged; json-schema-org/JSON-Schema-Test-Suite format tests | IETF Trust and the RFC's copyright statement (RFCs); MIT |
| WebSocket peer | `tools/conformance/websocket/fetch.py` | python-websockets | BSD 3-Clause |
| Protobuf conformance runner | `tools/conformance/protobuf/run.py` | protocolbuffers/protobuf, abseil-cpp, jsoncpp (built in the sandbox) | BSD 3-Clause; Apache-2.0; MIT |
| Protobuf schema sets | `tools/protobuf_schemas/fetch.py` | Real-world `.proto` files, one pin each | Per project |
| Unicode test suites | `tools/conformance/unicode/fetch.py` | Unicode, Inc. | Unicode License v3 |
| vte test source | `tools/conformance/vt/fetch.py` | alacritty/vte | MIT |
| gRPC and HTTP/2 test peers and HPACK stories | `tools/grpc/conformance/` | grpc, grpc-go, http2jp/hpack-test-case | Apache-2.0; MIT |
| PNG, BMP and JPEG test suites | `tools/portable/image_conformance/` | PngSuite, bmpsuite, libjpeg-turbo and others listed in `manifest.json` | Per suite; fetched with its license file |
| Third-party programs | `corpus/upstream`, `tools/fetch_upstreams.py` | Many | Per project; compiled only in the sandbox |
| Managed PostgreSQL | `stdlib/Extensions/Postgres/managed.jai` | theseus-rs/postgresql-binaries | Downloaded when the program asks for it |

## Build and package dependencies

- Rust crates linked into `jacket`, `jaic`, `jailint`, the language server and the wasm builds are listed in `Cargo.lock`. A release archive carries their licences, with those of the Rust standard library the same binaries link, in `THIRD_PARTY_RUST.txt`, and those of the browser compiler in `playground/THIRD_PARTY_RUST.txt`. `deny.toml` allows only permissive licenses for them.
- The VS Code extension bundles `vscode-languageclient` and its dependencies (MIT) into `dist/extension.cjs`.
- The Neovim plugin, the editor grammars and the docs site pull in no third-party code.

## Adding third-party material

1. Put the upstream license text in a `LICENSE-<project>` file in the folder that holds the material, taken from the upstream repository at a named commit. Keep its copyright line as it is.
2. Name the source and commit in a header line of the file or in a `SOURCE.txt` beside it.
3. Add a row here.
4. A library that ships in an archive goes in `tools/bindings/sources.json` with its `license` files, so the archive carries them under `licenses/`.
