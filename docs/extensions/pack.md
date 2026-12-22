# Pack

`Extensions/Pack` has compact encodings for vertex data, textures and network messages: half floats, normalized integers, packed color words, unit vectors in 16 to 32 bits, rotations in 32 and a bit packer. A vertex of three `float32` positions, a float normal and a four-float color is 40 bytes, and with half positions, an octahedral normal and an 8-bit color it's 14. The word layouts are the bits of the Vulkan, OpenGL and Direct3D formats of the same names, so a packed word uploads as it is, and inputs and outputs are [Linear](linear.md)'s `Vec2`, `Vec3` and `Vec4`. The interpreter and compiled code give the same results.

```jai
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Pack";

main :: () {
    half := to_half(Vec3.{ 1.5, -2, 100 });               // 6 bytes
    normal := pack_octahedral24(Vec3.{ 0, 0, 1 });        // 24 bits in a u32
    color := pack_unorm8(Vec4.{ 1, 0.5, 0, 1 });          // 4 bytes
    print("% % %\n", to_float(half), unpack_octahedral24(normal), color);

    w: Bit_Writer;
    defer free_bit_writer(*w);
    write_bits(*w, 5, 3);
    write_bits(*w, 17, 5);
    write_quantized(*w, 123.4, -500, 500, 14);
    bytes := bit_writer_bytes(*w);
    print("% % bytes\n", bytes[0], bytes.count);

    r := Bit_Reader.{ bytes = bytes };
    print("% % ", read_bits(*r, 3), read_bits(*r, 5));
    print("% %\n", formatFloat(read_quantized(*r, -500, 500, 14), trailing_width = 2), r.overrun);
}
```

```text
{1.5, -2, 100} {0, 0, 1} {255, 128, 0, 255}
141 3 bytes
5 17 123.39 false
```

## Half floats

`Half` is IEEE binary16 held as `bits: u16`, 11 significant bits and a range up to 65504 (`HALF_MAX`), with `Half2`, `Half3` and `Half4` of fields `x y z w` and the array `e`. `to_half` rounds to nearest, ties to even: values from 65520 up become infinity, tiny ones subnormals or zero, the sign of zero is kept and NaN stays NaN, while `to_float` is exact for every pattern. Both take a scalar, a vector or a slice with a destination (`to_half(source, destination)` returns how many it converted), and the conversion is software, so it needs no hardware support. Integers above 2048 aren't all exact and a position such as 5000.3 is only good to about 4, so halves are for small values or ones relative to a local origin. There's no `Half` arithmetic: convert to `float32` first.

## Normalized integers and color words

`pack_unorm8` and `unpack_unorm8` map 0 to 1 onto `u8`, `pack_snorm8` maps -1 to 1 onto -127 to 127 (so 0 is exact, and -128 reads as -1), and the `16` forms do the same with `u16` and `s16`, each for a `float32` or a vector, clamping out-of-range values, giving 0 for NaN and rounding to nearest. `pack_unorm4x8`, `pack_snorm4x8`, `pack_unorm2x16` and `pack_snorm2x16` put four or two in a `u32`, lowest in `x`, as GLSL's `packUnorm4x8` does.

| Procedure | Layout | Range |
| --- | --- | --- |
| `pack_rgb10a2` | 10 bits each of red, green and blue, 2 of alpha | 0 to 1 |
| `pack_r11g11b10f` | 11-bit red and green floats, 10-bit blue, no sign | 0 to 65024 (blue 64512) |
| `pack_rgb9e5` | three 9-bit mantissas sharing a 5-bit exponent | 0 to 65408 |

The two float formats turn negatives into 0. R11G11B10F keeps NaN and positive infinity and clamps larger finite values to the largest, with subnormals below 2^-14, while RGB10A2 and RGB9E5 give 0 for NaN and RGB9E5 clamps anything above 65408, infinity included. RGB9E5 rounds mantissas halves up and its exponent follows the largest channel, so small channels beside a large one lose precision. Each has an `unpack_` form. The rules follow `EXT_packed_float` (sections 2.1.A and 2.1.B, code values in Khronos Data Format Specification sections 10.2 and 10.3), `EXT_texture_shared_exponent` section 3.8.1 and Vulkan's fixed-point conversion; where Vulkan lets an implementation round finite overflow to the largest value or infinity, this takes the largest, as the extension does. The expected values in the tests come from those definitions rather than a published table.

## Unit vectors and rotations

`pack_octahedral16`, `24` and `32` store a direction as two signed normalized coordinates on a folded octahedron, within 0.7, 0.05 and 0.003 degrees; a zero or non-finite vector packs as +Z, others are normalized, and `octahedral_encode` and `octahedral_decode` give the unquantized square coordinates. `pack_quat32` and `pack_quat64` store a unit quaternion's three smallest components (10 or 20 bits each) and the index of the largest, within 0.3 and 0.0003 degrees, `q` and `-q` packing alike and zero as the identity.

## Bit packing

`Bit_Writer` collects bits into `bytes` and `Bit_Reader` reads them back from a slice, a value's lowest bit first and bytes filling from their lowest, so 5 in 3 bits then 17 in 5 is the byte 141. `write_bits` and `read_bits` take 0 to 64 bits, `write_bool` and `read_bool` one, `write_quantized(*w, x, low, high, bits)` and `read_quantized` a float over a range, off by at most half a level (`quantize` and `dequantize` give the level itself), `align_to_byte` and `skip_to_byte` move to a byte boundary and `bit_writer_bytes` and `free_bit_writer` get and release the bytes. Reading past the end returns zeros and sets `overrun`, so check it after reading untrusted data. For the byte order of whole integers use `byte_swap` from `Bit_Operations`.
