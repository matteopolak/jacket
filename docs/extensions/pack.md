# Pack

`#import "Extensions/Pack"` provides compact encodings for vertex data, textures and network messages: half floats, normalized integers, packed color words, unit vectors in 16 to 32 bits, rotations in 32 bits and a bit packer. The module header comment is a tutorial with a vertex-format and a network-snapshot example; this page lists what is in it and how it is tested.

```jai
#import "Extensions/Linear";
#import "Extensions/Pack";

position := to_half(Vec3.{ 1.5, -2, 100 });             // Half3, 6 bytes
normal := pack_octahedral24(Vec3.{ 0, 0, 1 });          // 24 bits in a u32
color := pack_unorm8(Vec4.{ 1, 0.5, 0, 1 });            // Vec(4, u8)
```

The word layouts are the bits of the Vulkan, OpenGL and Direct3D formats of the same names, so a packed word uploads as it is. Inputs and outputs are `Vec2`, `Vec3` and `Vec4` from `Extensions/Linear`.

## Half floats

`Half` is an IEEE binary16 value held as `bits: u16`, with 11 significant bits and a range up to 65504 (`HALF_MAX`), down to `HALF_SMALLEST_NORMAL` and, less precisely, `HALF_SMALLEST_SUBNORMAL`. `Half2`, `Half3` and `Half4` hold two to four halves, with fields `x y z w` and the array `e`.

- `to_half(x)` rounds to nearest, ties to even. Values from 65520 up become infinity, tiny values become subnormals or zero, the sign of zero is kept, and a NaN stays a NaN.
- `to_float(h)` is exact for every pattern.
- Both take a `Vec2`, `Vec3` or `Vec4` (and the matching `Half_Vec`), or a slice and a destination slice: `to_half(source, destination)` returns how many it converted.

The conversion is software, so it does not depend on hardware support.

## Normalized integers

| Procedure | Maps |
| --- | --- |
| `pack_unorm8`, `unpack_unorm8` | 0 to 1 and `u8` 0 to 255 |
| `pack_snorm8`, `unpack_snorm8` | -1 to 1 and `s8` -127 to 127 (-128 reads as -1) |
| `pack_unorm16`, `unpack_unorm16` | 0 to 1 and `u16` |
| `pack_snorm16`, `unpack_snorm16` | -1 to 1 and `s16` -32767 to 32767 |

Each takes a `float32` or a vector (`Vec(N, u8)` and so on). Out-of-range values clamp, NaN gives 0, and rounding is to nearest. `pack_unorm4x8`, `pack_snorm4x8`, `pack_unorm2x16` and `pack_snorm2x16` (with `unpack_` forms) put four or two values in one `u32`, the lowest in `x`, as GLSL's `packUnorm4x8` does.

## Color words

| Procedure | Layout | Range |
| --- | --- | --- |
| `pack_rgb10a2` | red, green, blue 10 bits each, alpha 2 bits | 0 to 1 |
| `pack_r11g11b10f` | red and green 11-bit floats, blue a 10-bit float, no sign | 0 to 65024 (blue 64512) |
| `pack_rgb9e5` | three 9-bit mantissas and a shared 5-bit exponent | 0 to 65408 |

Negative values and negative infinity become 0 in the two float formats, and NaN gives 0 in RGB10A2 and RGB9E5 and stays NaN in R11G11B10F. In R11G11B10F, finite values above the largest clamp to it (65024, blue 64512) and positive infinity stays infinity; below the smallest normal, 2^-14, values become subnormals. In RGB9E5, anything above 65408, infinity included, clamps to 65408. RGB9E5 rounds mantissas to nearest with halves up, and its exponent follows the largest channel, so small channels next to a large one lose precision. Each has an `unpack_` form that returns a `Vec4` or `Vec3`.

The rules come from published definitions: R11G11B10F from `EXT_packed_float` sections 2.1.A and 2.1.B (the value of every code is in sections 10.2 and 10.3 of the Khronos Data Format Specification, which Vulkan's "Unsigned 11-Bit Floating-Point Numbers" and "Unsigned 10-Bit Floating-Point Numbers" refer to), RGB9E5 from `EXT_texture_shared_exponent` section 3.8.1, and RGB10A2 from Vulkan's "Conversion from Floating-Point to Normalized Fixed-Point". Vulkan's "Floating-Point Format Conversions" lets an implementation round finite overflow either to the largest finite value or to infinity, and this module takes the first, as the extension does.

## Unit vectors and rotations

- `pack_octahedral16`, `pack_octahedral24` and `pack_octahedral32` store a direction as two signed normalized coordinates on a folded octahedron. The worst angle between a direction and its decoded form is under 0.7, 0.05 and 0.003 degrees. A zero or non-finite vector packs as +Z, and a vector that is not unit length is normalized. `octahedral_encode` and `octahedral_decode` give the unquantized square coordinates.
- `pack_quat32` and `pack_quat64` store a unit quaternion as its three smallest components (10 or 20 bits each) and the index of the largest. The rotation error is under 0.3 and 0.0003 degrees. `q` and `-q` pack alike, and a zero quaternion packs as the identity.

## Bit packing

`Bit_Writer` collects bits into `bytes`; `Bit_Reader` reads them back from a byte slice. A value's lowest bit goes first and bytes fill from their lowest bit, so writing 5 in 3 bits and then 17 in 5 bits gives the byte 141.

| Procedure | Does |
| --- | --- |
| `write_bits(*w, value, count)`, `read_bits(*r, count)` | 0 to 64 bits |
| `write_bool`, `read_bool` | one bit |
| `write_quantized(*w, x, low, high, bits)`, `read_quantized(*r, low, high, bits)` | a float over a range in `bits` bits, off by at most half a level |
| `quantize`, `dequantize` | the level number of a float, and back |
| `align_to_byte`, `skip_to_byte` | move to the next byte boundary |
| `bit_writer_bytes`, `free_bit_writer` | the written bytes, and release them |

Reading past the end returns zero bits and sets `overrun`. For the byte order of whole integers use `byte_swap` from `Bit_Operations`.

## Tests

The tests are in `stdlib/Extensions/Pack/tests/`:

- `conformance.jai` compares against values computed in Python by `tools/pack_conformance/generate.py`: all 65,536 half patterns decoded and thousands of float32 values encoded (including every kind of tie) against `struct`'s IEEE binary16 codec, every R11G11B10F code and encodings of random values, ties, overflow and denormals in exact rational arithmetic, and RGB9E5 by the shared-exponent algorithm in exact rational arithmetic.
- `properties.jai` checks error bounds on random inputs (normalized integers, octahedral directions, quaternions, the color words), exact round trips of every integer, and the bit packer's layout and round trips.

```sh
jacket test --path stdlib/Extensions/Pack
```

The generator needs only the Python standard library. `jacket test` runs it before building the tests when the file `target/pack-conformance/expected.jai` is missing, so the values are not committed. To rebuild them after changing the cases:

```sh
PYTHONPATH=tools python3 tools/pack_conformance/generate.py
```

## Limits

- The R11G11B10F and RGB9E5 expected values come from the format definitions cited above, not from a published table of values.
- There is no `Half` arithmetic: convert to `float32` to calculate.
