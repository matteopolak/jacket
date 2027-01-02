// Component payloads as protobuf, driven by type information.
//
// A struct becomes a message: member number N (counting the members that can be sent, from 1) is
// field N. Integers are varints (zigzag when signed), floats are `fixed32`/`fixed64`, strings are
// length-delimited, nested structs (Vec3, Transform...) are sub-messages and fixed arrays are
// repeated fields. An asset handle (`Handle(T)`) is the asset's name, so each side finds it in its
// own pools. Notes on a member change how it is sent:
//
//   `@Quantize(0.01)`  floats (also inside a nested Vec3) become zigzag varints of value / step;
//                      on a Quat it selects the 32-bit smallest-three form
//   `@SmallestThree`  a Quat in 32 bits
//   `@Local`           never sent
//   `@Full`            overrides a default so the member is sent at full precision
//
// A *delta* encoding writes only the fields that differ from a baseline; a field that is not
// there keeps its baseline value, which is what protobuf's merge rule already means. A full
// encoding writes every field, so any protobuf decoder of the generated schema reads it as is.

// How a member travels on the wire.
Wire_Kind :: enum u8 {
    U32;
    U64;
    S32;
    S64;
    BOOL;
    F32;
    F64;
    STRING;
    QFLOAT; // a float sent as a zigzag varint of value / step
    QUAT3; // a quaternion in 32 bits
    ENTITY; // an entity handle, sent as its network id
    ASSET; // an asset handle, sent as the asset's name
    STRUCT;
    ARRAY; // a fixed array of any of the above
}

// One member of a struct, ready to encode.
Field_Codec :: struct {
    number: u32;
    name: string;
    offset: s64;
    kind: Wire_Kind;
    size: s32; // bytes of the scalar in memory (the element for arrays)
    is_signed: bool;
    step: float;
    inverse_step: float;
    nested: *Struct_Codec; // STRUCT, or the element of a struct array
    handle: *Type_Info_Struct; // ASSET, or the element of a handle array: the `Handle(T)`
    element: Wire_Kind; // ARRAY: how one element travels
    element_stride: s64;
    count: s32; // ARRAY
}

// A struct's members, ready to encode.
Struct_Codec :: struct {
    info: *Type_Info_Struct;
    name: string; // schema message name
    step: float; // inherited `@Quantize` step (0: none)
    owns_name: bool; // `name` was allocated for this codec (quantized variants)
    fields: [..] Field_Codec;
    skipped: [..] string; // members that cannot be sent
}

// Turns entity and asset handles into what means the same on both sides, and back, while a message
// is encoded or decoded. Net sets one around everything it sends and receives; with none set, these
// members travel empty.
Wire_Map :: struct {
    user: *void;
    entity_to_wire: (user: *void, entity: Entity) -> u32;
    entity_from_wire: (user: *void, id: u32) -> Entity;
    asset_to_wire: (user: *void, handle: *Type_Info_Struct, value: *u8) -> string;
    asset_from_wire: (user: *void, handle: *Type_Info_Struct, name: string, value: *u8);
}

// The map used by `Entity` and `Handle(T)` members. Set by Net while it encodes and decodes.
wire_map: Wire_Map;

// A note added to a member from outside its struct (for engine types that carry no notes).
Note_Override :: struct {
    type_name: string;
    member: string;
    note: string;
}

// Adds a note to `member` of struct `T` as if it were written in the struct, for example
// `net_override_note(Transform, "position", "Quantize(0.01)")`. Call before hosting or joining.
net_override_note :: (T: Type, member: string, note: string) {
    info := cast(*Type_Info_Struct) T;
    array_add(*note_overrides, .{ info.name, member, note });
    clear_codecs();
}

// The codec for a struct type, built on first use.
codec_for :: (type: Type) -> *Struct_Codec {
    info := cast(*Type_Info_Struct) type;
    assert(info.type == .STRUCT, "only structs can be encoded");
    return find_codec(info, 0);
}

// Appends the encoding of the struct at `value`. With a `baseline`, only the fields that differ.
encode_struct :: (w: *Byte_Writer, codec: *Struct_Codec, value: *u8, baseline: *u8 = null) {
    for *codec.fields encode_field(w, it, value, baseline);
}

// Merges the encoded fields in `bytes` into the struct at `dest`. Returns false if the bytes are
// damaged (what was read before the damage is kept).
decode_struct :: (bytes: [] u8, codec: *Struct_Codec, dest: *u8) -> bool {
    r := reader_of(bytes);
    decode_fields(*r, codec, dest);
    return !r.failed;
}

// Whether two values of the struct would encode identically.
struct_equal :: (codec: *Struct_Codec, a: *u8, b: *u8) -> bool {
    for *codec.fields if !field_equal(it, a + it.offset, b + it.offset) return false;
    return true;
}

// The schema text (proto3) for these structs and every struct they contain.
//
// Call it at compile time to get the wire schema of the components a game replicates:
//
// ```jai,no_run
// Wire :: #import "Extensions/Protobuf/Schema"(TEXT = #run schema_text(.[Health, Score]));
// ```
schema_text :: (types: [] Type) -> string {
    sb: String_Builder;

    append(*sb, "syntax = \"proto3\";\n\n");

    emitted: [..] *Struct_Codec;
    emitted.allocator = temp;

    for types emit_schema(*sb, codec_for(it), *emitted);

    return builder_to_string(*sb);
}

// The schema text of a single component (with the messages it contains), the thing its hash covers.
component_schema_text :: (type: Type) -> string {
    sb: String_Builder;
    emitted: [..] *Struct_Codec;
    emitted.allocator = temp;
    emit_schema(*sb, codec_for(type), *emitted);

    return builder_to_string(*sb);
}

// The 32-bit smallest-three form of a unit quaternion: `Extensions/Pack`'s `pack_quat32`, with
// the three 10-bit values in Net's order. Two bits say which component was largest (left out);
// the first of the others is in bits 20 to 29, the second in 10 to 19 and the third in 0 to 9.
pack_quaternion :: (q: Quat) -> u32 {
    return swap_outer_values(Pack.pack_quat32(.{ q.x, q.y, q.z, q.w }));
}

// Inverse of `pack_quaternion` (accurate to about 0.0014 per component).
unpack_quaternion :: (packed: u32) -> Quat {
    q := Pack.unpack_quat32(swap_outer_values(packed));
    return .{ q.x, q.y, q.z, q.w };
}

#scope_module

// Swaps the low and high 10-bit values of a smallest-three word: `pack_quat32` puts the first
// component in bits 0 to 9, Net's wire puts it in bits 20 to 29.
swap_outer_values :: (packed: u32) -> u32 {
    return (packed & 0xC00F_FC00) | ((packed & 0x3FF) << 20) | ((packed >> 20) & 0x3FF);
}

note_overrides: [..] Note_Override;
codec_cache: [..] *Struct_Codec;

// Frees every cached codec.
clear_codecs :: () {
    for codec_cache {
        if it.owns_name free(it.name.data,, context.default_allocator);
        array_free(it.fields);
        array_free(it.skipped);
        free(it);
    }

    array_free(codec_cache);
}

// The notes of a member: its own, then any added from outside.
member_notes :: (info: *Type_Info_Struct, member: *Type_Info_Struct_Member) -> [..] string {
    notes: [..] string;
    notes.allocator = temp;

    for member.notes array_add(*notes, it);

    for note_overrides if it.type_name == info.name && it.member == member.name array_add(*notes, it.note);

    // Engine types carry no notes; give the common ones sensible precision.
    if info.name == "Transform" {
        if member.name == "position" array_add(*notes, "Quantize(0.001)");
        if member.name == "rotation" array_add(*notes, "SmallestThree");
    }

    return notes;
}

// `@Quantize(step)`: the precision a number is sent with.
Quantize_Note :: struct {
    step: float; @Positional @Required
} @Note("Quantize")

// The name a struct goes by in the schema. Linear's types are instances of one polymorphic struct
// each (every vector's own name is `Vec`), so they are named by their alias.
schema_type_name :: (info: *Type_Info_Struct) -> string {
    type := cast(*Type_Info) info;
    if type == cast(*Type_Info) Vec2 return "Vec2";
    if type == cast(*Type_Info) Vec3 return "Vec3";
    if type == cast(*Type_Info) Vec4 return "Vec4";
    if type == cast(*Type_Info) Quat return "Quat";

    return info.name;
}

// The codec for a struct type and quantization step, made on first use and cached.
find_codec :: (info: *Type_Info_Struct, step: float) -> *Struct_Codec {
    for codec_cache if it.info == info && it.step == step return it;

    codec := New(Struct_Codec,, context.default_allocator);
    codec.info = info;
    codec.name = schema_type_name(info);
    codec.step = step;
    codec.fields.allocator = context.default_allocator;
    codec.skipped.allocator = context.default_allocator;

    if !codec_cache.allocator.proc codec_cache.allocator = context.default_allocator;

    array_add(*codec_cache, codec);

    if step != 0 {
        // The codec outlives temporary storage, so its name is allocated like the codec itself.
        push_allocator(context.default_allocator);
        codec.name = sprint("%_q%", schema_type_name(info), cast(s64) (1 / step + 0.5));
        codec.owns_name = true;
    }

    number: u32 = 1;

    for *member: info.members {
        if member.flags & (.CONSTANT | .OVERLAY) continue;

        field: Field_Codec;
        field.number = number;
        field.name = member.name;
        field.offset = member.offset_in_bytes;

        if build_field(*field, info, member, step) {
            array_add(*codec.fields, field);
            number += 1;
        } else {
            array_add(*codec.skipped, member.name);
        }
    }

    return codec;
}

// Fills `field` for a member; false if the member cannot be sent.
build_field :: (field: *Field_Codec, info: *Type_Info_Struct, member: *Type_Info_Struct_Member,
                inherited: float) -> bool {
    step := inherited;
    smallest := false;

    for note: member_notes(info, member) {
        parsed, problem := Reflect.parse_note(note,, temp);

        if problem continue;

        if Reflect.same_name(parsed.name, "Local") return false;

        if Reflect.same_name(parsed.name, "Full") {
            step = 0;
            smallest = false;
        }

        if Reflect.same_name(parsed.name, "SmallestThree") smallest = true;

        if Reflect.same_name(parsed.name, "Quantize") {
            quantize := Reflect.read_note(string.[note], Quantize_Note,, temp);

            if !quantize.problems.count && quantize.value.step > 0 step = quantize.value.step;
        }
    }

    type := member.type;

    if type.type == .ARRAY {
        array := cast(*Type_Info_Array) type;
        if array.array_type != .FIXED return false;

        field.kind = .ARRAY;
        field.count = cast(s32) array.array_count;
        field.element_stride = array.element_type.runtime_size;
        if !scalar_kind(field, array.element_type, step, smallest, *field.element) return false;

        field.step = step;
        field.inverse_step = ifx step != 0 then 1 / step else 0;

        return true;
    }

    if !scalar_kind(field, type, step, smallest, *field.kind) return false;

    field.step = step;
    field.inverse_step = ifx step != 0 then 1 / step else 0;

    return true;
}

// Picks the wire kind of a (non-array) type. Sets size, signedness and the nested codec.
scalar_kind :: (field: *Field_Codec, type: *Type_Info, step: float, smallest: bool, kind: *Wire_Kind) -> bool {
    field.size = cast(s32) type.runtime_size;

    if #complete type.type == {
        case .INTEGER;
            signed := (cast(*Type_Info_Integer) type).signed;

            field.is_signed = signed;
            if type.runtime_size == 8 kind.* = ifx signed then .S64 else .U64;
            else kind.* = ifx signed then .S32 else .U32;

            return true;
        case .ENUM;
            signed := (cast(*Type_Info_Enum) type).internal_type.signed;

            field.is_signed = signed;
            if type.runtime_size == 8 kind.* = ifx signed then .S64 else .U64;
            else kind.* = ifx signed then .S32 else .U32;

            return true;
        case .BOOL;
            kind.* = .BOOL;
            return true;
        case .FLOAT;
            if type.runtime_size == 8 {
                kind.* = .F64;
            } else if step != 0 {
                kind.* = .QFLOAT;
            } else {
                kind.* = .F32;
            }

            return true;
        case .STRING;
            kind.* = .STRING;
            return true;
        case .STRUCT;
            struct_info := cast(*Type_Info_Struct) type;

            if struct_info.name == "Entity" {
                kind.* = .ENTITY;
                return true;
            }

            if is_handle_type(type) {
                kind.* = .ASSET;
                field.handle = struct_info;
                return true;
            }

            if type == cast(*Type_Info) Quat && (smallest || step != 0) {
                kind.* = .QUAT3;
                return true;
            }

            if struct_info.textual_flags & .UNION return false;

            kind.* = .STRUCT;
            field.nested = find_codec(struct_info, step);

            return true;
        case .POINTER; return false;
        case .PROCEDURE; return false;
        case .VOID; return false;
        case .ARRAY; return false;
        case .OVERLOAD_SET; return false;
        case .ANY; return false;
        case .POLYMORPHIC_VARIABLE; return false;
        case .TYPE; return false;
        case .CODE; return false;
        case .UNTYPED_LITERAL; return false;
        case .UNTYPED_ENUM; return false;
        case .SCOPE; return false;
        case .VARIANT; return false;
    }

    return false;
}

// The protobuf wire type a field of this kind uses.
wire_type_of :: (kind: Wire_Kind) -> Wire_Type {
    if #complete kind == {
        case .U32; return .VARINT;
        case .U64; return .VARINT;
        case .S32; return .VARINT;
        case .S64; return .VARINT;
        case .BOOL; return .VARINT;
        case .QFLOAT; return .VARINT;
        case .ENTITY; return .VARINT;
        case .ASSET; return .LENGTH;
        case .F32; return .FIXED32;
        case .QUAT3; return .FIXED32;
        case .F64; return .FIXED64;
        case .STRING; return .LENGTH;
        case .STRUCT; return .LENGTH;
        case .ARRAY; return .LENGTH;
    }
}
