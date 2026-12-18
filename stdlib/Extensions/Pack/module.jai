// Compact encodings for vertex data, textures and network messages: half floats, normalized
// integers, packed color formats, unit vectors in 16 to 32 bits, rotations in 32 bits, and a bit
// packer for fields of any width. Every conversion is exact where the format allows it and rounds
// to nearest otherwise, and gives the same result in the interpreter and in compiled code.
//
// ## Why pack
//
// Memory bandwidth, not arithmetic, limits most graphics and networking code. A vertex of three
// `float32` positions, a `float32` normal and a four-float color is 40 bytes; with half positions,
// an octahedral normal and an 8-bit color it is 14. A snapshot of a hundred entities every tick
// is cheaper to send when a position is 3 x 14 bits than 3 x 32. The packed form is also what the
// GPU reads: the layouts here are the bits of Vulkan, OpenGL and Direct3D formats of the same
// name, so a packed word uploads as it is.
//
// ## The encodings
//
// - Half floats: [Half] and [to_half] / [to_float], one value or a [Vec2], [Vec3] or [Vec4]
//   ([Half2], [Half3], [Half4]). 11 significant bits, range up to 65504. Exact IEEE binary16,
//   with subnormals, infinities and NaN.
// - Normalized integers: [pack_unorm8] (0 to 1 as 0 to 255), [pack_snorm8] (-1 to 1 as -127 to
//   127), and the 16-bit forms, for scalars and vectors, plus the `pack_unorm4x8` style words that
//   put four or two values in a `u32`.
// - Color words: [pack_rgb10a2] (10 bits per color channel, 2 for alpha), [pack_r11g11b10f] (small
//   floats for HDR color) and [pack_rgb9e5] (three mantissas sharing one exponent).
// - Unit vectors: [pack_octahedral16], [pack_octahedral24] and [pack_octahedral32] store a
//   direction (a normal or tangent) as two coordinates on an unfolded octahedron.
// - Rotations: [pack_quat32] and [pack_quat64] store a unit quaternion as its three smallest
//   components and the index of the largest.
// - Bits: [Bit_Writer] and [Bit_Reader] write and read values of 1 to 64 bits, and
//   [write_quantized] stores a float over a known range in a chosen number of bits.
//
// For the byte order of whole integers use `byte_swap` from `Bit_Operations`; the encodings here
// are values, and where they go in memory is up to you.
//
// ## A worked example
//
// ```jai
// #import "Extensions/Linear";
// // A vertex: half positions, an octahedral normal and an 8-bit color.
// Vertex :: struct {
//     position: Half3; // 6 bytes
//     normal: u32; // 4 bytes, 24 bits used
//     color: Vec(4, u8); // 4 bytes
// }
//
// make_vertex :: (position: Vec3, normal: Vec3, color: Vec4) -> Vertex {
//     return .{ to_half(position), pack_octahedral24(normal), pack_unorm8(color) };
// }
//
// v := make_vertex(Vec3.{ 1.5, -2, 100 }, Vec3.{ 0, 0, 1 }, Vec4.{ 1, 0.5, 0, 1 });
// assert(to_float(v.position) == Vec3.{ 1.5, -2, 100 });
// assert(unpack_octahedral24(v.normal) == Vec3.{ 0, 0, 1 });
// assert(unpack_unorm8(v.color) == Vec4.{ 1, 128.0 / 255, 0, 1 });
//
// // A network snapshot: an entity id (10 bits), a position over -500 to 500 in 14 bits
// // per axis, a step of 0.06, and a heading as a 32-bit quaternion.
// w: Bit_Writer;
// write_bits(*w, 731, 10);
// write_quantized(*w, 123.4, -500, 500, 14);
// write_quantized(*w, -87.6, -500, 500, 14);
// write_bits(*w, pack_quat32(from_axis_angle(Quat, Vec3.Y, 0.7)), 32);
//
// r := Bit_Reader.{ bytes = bit_writer_bytes(*w) };
// assert(read_bits(*r, 10) == 731);
// assert(Math.abs(read_quantized(*r, -500, 500, 14) - 123.4) < 0.04);
// assert(Math.abs(read_quantized(*r, -500, 500, 14) - -87.6) < 0.04);
// assert(Math.abs(angle_between(unpack_quat32(cast(u32) read_bits(*r, 32)), from_axis_angle(Quat, Vec3.Y, 0.7))) < 0.005);
// assert(w.bytes.count == 9); // 70 bits
// free_bit_writer(*w);
// ```
//
// ## Common pitfalls
//
// - Half floats have 11 significant bits: integers above 2048 are not all exact, and a position
//   such as 5000.3 is only good to about 4. Use them for values that are small or relative to a
//   local origin, not for world coordinates.
// - Normalized integers clamp: [pack_unorm8] of 1.2 is 255. A value that must keep its range, such
//   as an HDR color, belongs in [pack_r11g11b10f], [pack_rgb9e5] or halves.
// - `snorm` formats have no -128: [pack_snorm8] gives -127 to 127 so that 0 is exact and the range is
//   symmetric, and [unpack_snorm8] reads -128 as -1.
// - R11G11B10F and RGB9E5 have no sign: negative values become 0. RGB9E5 shares an exponent, so a
//   small channel next to a large one loses precision, and R11G11B10F has no alpha.
// - Octahedral and quaternion encodings are lossy: a direction comes back with its length set to 1,
//   within a stated angle (0.7, 0.05 and 0.003 degrees for 16, 24 and 32 bits). Normals that are
//   not unit length lose their length.
// - Quaternions: `q` and `-q` are the same rotation and pack alike. A zero quaternion packs as the
//   identity.
// - The bit packer fills each byte from its lowest bit and a value's low bit goes first. Read
//   fields in the order and widths you wrote them, and check `overrun` after reading untrusted data.

// test: timeout(120)

#import "Basic";
Math :: #import "Math";
#import "Extensions/Linear";

#scope_module

// The members of the struct type `T`, and none for any other type: an untyped literal such as
// `.{ 1, 2, 3 }` arrives as `void`, whose type info is too small to hold a member list.
struct_members :: (T: Type) -> [] Type_Info_Struct_Member {
    info := cast(*Type_Info) T;

    if info.type != .STRUCT {
        empty: [] Type_Info_Struct_Member;
        return empty;
    }

    return (cast(*Type_Info_Struct) info).members;
}

vector_is_float32 :: (V: Type, lowest: int, highest: int) -> bool, string {
    lanes := 0;
    is_float := false;

    for struct_members(V) {
        if it.name == "x" is_float = (cast(*Type_Info) it.type).type == .FLOAT && (cast(*Type_Info) it.type).runtime_size == 4;
        if it.name == "x" || it.name == "y" || it.name == "z" || it.name == "w" lanes += 1;
    }

    if !is_float || lanes < lowest || lanes > highest {
        return false, tprint("Pack: this takes a float32 vector of % to % elements (Vec2, Vec3 or Vec4), not %", lowest, highest, V);
    }

    return true, "";
}

// Whether `V` is a vector of `lowest` to `highest` integer elements of `size` bytes, signed or not.
vector_has_elements :: (V: Type, size: int, signed: bool, name: string, lowest: int, highest: int) -> bool, string {
    lanes := 0;
    matches := false;

    for struct_members(V) {
        if it.name == "x" {
            t := cast(*Type_Info) it.type;
            if t.type == .INTEGER {
                integer := cast(*Type_Info_Integer) t;
                matches = integer.runtime_size == size && (integer.signed == signed);
            }
        }

        if it.name == "x" || it.name == "y" || it.name == "z" || it.name == "w" lanes += 1;
    }

    if !matches || lanes < lowest || lanes > highest {
        return false, tprint("Pack: this takes a vector of % to % elements of type %, not %", lowest, highest, name, V);
    }

    return true, "";
}

#load "half.jai";
#load "normalized.jai";
#load "formats.jai";
#load "directions.jai";
#load "bits.jai";
