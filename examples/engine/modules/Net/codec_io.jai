// The encoding and decoding routines behind `Struct_Codec` (see codec.jai).

#scope_module

// Reads an integer of `size` bytes at `p`.
load_integer :: (p: *u8, size: s32, signed: bool) -> s64 {
    if size == {
        case 1; return ifx signed then cast(s64) (<<cast(*s8) p) else cast(s64) (<<p);
        case 2; return ifx signed then cast(s64) (<<cast(*s16) p) else cast(s64) (<<cast(*u16) p);
        case 4; return ifx signed then cast(s64) (<<cast(*s32) p) else cast(s64) (<<cast(*u32) p);
    }

    return <<cast(*s64) p;
}

// Writes an integer of `size` bytes at `p`.
store_integer :: (p: *u8, size: s32, value: s64) {
    if size == {
        case 1; (<<p) = cast,trunc(u8) value;
        case 2; (<<cast(*u16) p) = cast,trunc(u16) value;
        case 4; (<<cast(*u32) p) = cast,trunc(u32) value;
        case; (<<cast(*s64) p) = value;
    }
}

quantize_value :: inline (f: *Field_Codec, value: float) -> s64 {
    scaled := clamp(value * f.inverse_step, -2.0e9, 2.0e9);
    return cast(s64) floor(scaled + 0.5);
}

// Writes a value of `kind` with no tag.
put_scalar :: (w: *Byte_Writer, f: *Field_Codec, kind: Wire_Kind, p: *u8) {
    if #complete kind == {
        case .U32; put_varint(w, cast,no_check(u64) load_integer(p, f.size, false));
        case .U64; put_varint(w, cast,no_check(u64) load_integer(p, f.size, false));
        case .S32; put_svarint(w, load_integer(p, f.size, true));
        case .S64; put_svarint(w, load_integer(p, f.size, true));
        case .BOOL; put_varint(w, ifx (<<p) != 0 then 1 else 0);
        case .F32; put_fixed32(w, float_bits(<<cast(*float) p));
        case .F64; put_fixed64(w, double_bits(<<cast(*float64) p));
        case .QFLOAT; put_svarint(w, quantize_value(f, <<cast(*float) p));
        case .QUAT3; put_fixed32(w, pack_quaternion(<<cast(*Quat) p));
        case .ENTITY;
            id: u32;
            if wire_map.entity_to_wire id = wire_map.entity_to_wire(wire_map.user, <<cast(*Entity) p);

            put_varint(w, cast(u64) id);
        case .STRING;
            put_text(w, <<cast(*string) p);
        case .ASSET;
            name: string;
            if wire_map.asset_to_wire name = wire_map.asset_to_wire(wire_map.user, f.handle, p);

            put_text(w, name);
        case .STRUCT; encode_struct(w, f.nested, p, null);
        case .ARRAY; assert(false, "arrays do not nest");
    }
}

// Writes a string as its length and bytes.
put_text :: (w: *Byte_Writer, text: string) {
    put_varint(w, cast(u64) text.count);
    put_bytes(w, cast([] u8) text);
}

// Reads a value of `kind` (no tag) into memory.
get_scalar :: (r: *Byte_Reader, f: *Field_Codec, kind: Wire_Kind, p: *u8) {
    if #complete kind == {
        case .U32; store_integer(p, f.size, cast,no_check(s64) get_varint(r));
        case .U64; store_integer(p, f.size, cast,no_check(s64) get_varint(r));
        case .S32; store_integer(p, f.size, get_svarint(r));
        case .S64; store_integer(p, f.size, get_svarint(r));
        case .BOOL; (<<p) = ifx get_varint(r) != 0 then cast(u8) 1 else cast(u8) 0;
        case .F32; (<<cast(*float) p) = bits_float(get_fixed32(r));
        case .F64; (<<cast(*float64) p) = bits_double(get_fixed64(r));
        case .QFLOAT; (<<cast(*float) p) = cast(float) get_svarint(r) * f.step;
        case .QUAT3; (<<cast(*Quat) p) = unpack_quaternion(get_fixed32(r));
        case .ENTITY;
            id := cast(u32) get_varint(r);
            entity: Entity;

            if wire_map.entity_from_wire entity = wire_map.entity_from_wire(wire_map.user, id);

            (<<cast(*Entity) p) = entity;
        case .STRING;
            bytes := get_block(r);

            if !r.failed {
                target := cast(*string) p;
                target.* = intern(cast(string) bytes);
            }
        case .ASSET;
            name := cast(string) get_block(r);

            if r.failed return;

            if wire_map.asset_from_wire wire_map.asset_from_wire(wire_map.user, f.handle, name, p);
            else memset(p, 0, f.size);
        case .STRUCT;
            block := get_block(r);
            sub := reader_of(block);

            decode_fields(*sub, f.nested, p);
            if sub.failed r.failed = true;
        case .ARRAY; assert(false, "arrays do not nest");
    }
}

// Whether two scalar values are identical.
scalar_equal :: (f: *Field_Codec, kind: Wire_Kind, a: *u8, b: *u8) -> bool {
    if kind == {
        case .QFLOAT; return quantize_value(f, <<cast(*float) a) == quantize_value(f, <<cast(*float) b);
        case .QUAT3; return pack_quaternion(<<cast(*Quat) a) == pack_quaternion(<<cast(*Quat) b);
        case .STRING; return (<<cast(*string) a) == (<<cast(*string) b);
        case .STRUCT; return struct_equal(f.nested, a, b);
        case; return memcmp(a, b, f.size) == 0; // the rest compare bit for bit
    }
}

// Whether two values of a field (including arrays and nested structs) are identical.
field_equal :: (f: *Field_Codec, a: *u8, b: *u8) -> bool {
    if f.kind == .ARRAY {
        for 0..f.count - 1 {
            offset := it * f.element_stride;
            if !scalar_equal(f, f.element, a + offset, b + offset) return false;
        }

        return true;
    }

    return scalar_equal(f, f.kind, a, b);
}

// Writes one field as tag and value; with a baseline, only when it differs.
encode_field :: (w: *Byte_Writer, f: *Field_Codec, value: *u8, baseline: *u8) {
    p := value + f.offset;
    b: *u8;

    if baseline b = baseline + f.offset;

    if b && field_equal(f, p, b) return;

    if f.kind == {
        case .STRUCT;
            put_tag(w, f.number, .LENGTH);
            mark := begin_block(w);

            encode_struct(w, f.nested, p, b);
            end_block(w, mark);
        case .ARRAY;
            encode_array(w, f, p);
        case;
            put_tag(w, f.number, wire_type_of(f.kind));
            put_scalar(w, f, f.kind, p);
    }
}

// Writes a repeated field.
encode_array :: (w: *Byte_Writer, f: *Field_Codec, p: *u8) {
    if f.element == .STRUCT || f.element == .STRING || f.element == .ASSET {
        for 0..f.count - 1 {
            put_tag(w, f.number, .LENGTH);

            if f.element != .STRUCT {
                put_scalar(w, f, f.element, p + it * f.element_stride);
            } else {
                mark := begin_block(w);
                encode_struct(w, f.nested, p + it * f.element_stride, null);
                end_block(w, mark);
            }
        }

        return;
    }

    // Scalars are packed.
    put_tag(w, f.number, .LENGTH);
    mark := begin_block(w);

    for 0..f.count - 1 put_scalar(w, f, f.element, p + it * f.element_stride);

    end_block(w, mark);
}

// Reads fields until the end of the block, leaving absent fields as they were.
decode_fields :: (r: *Byte_Reader, codec: *Struct_Codec, dest: *u8) {
    array_index: [32] s32;

    while more(r) {
        number, type := get_tag(r);
        if number == 0 break;

        if number > cast(u32) codec.fields.count {
            skip_value(r, type);
            continue;
        }

        f := *codec.fields[number - 1];
        p := dest + f.offset;

        if f.kind == .ARRAY {
            decode_array_element(r, f, p, type, *array_index);
            continue;
        }

        if type != wire_type_of(f.kind) {
            skip_value(r, type);
            continue;
        }

        get_scalar(r, f, f.kind, p);
    }
}

// Reads one element of a repeated field into slot `index`.
decode_array_element :: (r: *Byte_Reader, f: *Field_Codec, p: *u8, type: Wire_Type, index: *[32] s32) {
    slot := cast(s64) f.number - 1;
    if slot >= 32 {
        skip_value(r, type);
        return;
    }

    if type == .LENGTH && f.element != .STRUCT && f.element != .STRING && f.element != .ASSET {
        // A packed run of scalars.
        block := get_block(r);
        sub := reader_of(block);
        i: s32;

        while more(*sub) && i < f.count {
            get_scalar(*sub, f, f.element, p + i * f.element_stride);
            i += 1;
        }

        index.*[slot] = i;
        if sub.failed r.failed = true;

        return;
    }

    if type != wire_type_of(f.element) {
        skip_value(r, type);
        return;
    }

    i := index.*[slot];

    if i >= f.count {
        skip_value(r, type);
        return;
    }

    get_scalar(r, f, f.element, p + i * f.element_stride);
    index.*[slot] = i + 1;
}

// The protobuf type name a field maps to in the generated schema.
proto_type :: (f: *Field_Codec, kind: Wire_Kind) -> string {
    if #complete kind == {
        case .U32; return "uint32";
        case .U64; return "uint64";
        case .S32; return "sint32";
        case .S64; return "sint64";
        case .BOOL; return "bool";
        case .F32; return "float";
        case .F64; return "double";
        case .STRING; return "string";
        case .QFLOAT; return "sint64";
        case .QUAT3; return "fixed32";
        case .ENTITY; return "uint32";
        case .ASSET; return "string";
        case .STRUCT; return f.nested.name;
        case .ARRAY; return "bytes";
    }

    return "bytes";
}

// Appends the protobuf message for a codec, and for the structs it uses, once each.
emit_schema :: (sb: *String_Builder, codec: *Struct_Codec, emitted: *[..] *Struct_Codec) {
    for emitted.* if it == codec return;

    array_add(emitted, codec);

    print_to_builder(sb, "message % {\n", codec.name);

    for codec.fields {
        if it.kind == .ARRAY {
            print_to_builder(sb, "  repeated % % = %;\n", proto_type(*it, it.element), it.name, it.number);
        } else {
            print_to_builder(sb, "  % % = %;\n", proto_type(*it, it.kind), it.name, it.number);
        }
    }

    for codec.skipped print_to_builder(sb, "  // not sent: %\n", it);

    append(sb, "}\n\n");

    for codec.fields if it.nested emit_schema(sb, it.nested, emitted);
}

// Whether two values are the same to within `epsilon`: floats may differ by that much, rotations
// by that much of their dot product; everything else must be equal.
struct_near :: (codec: *Struct_Codec, a: *u8, b: *u8, epsilon: float) -> bool {
    for *codec.fields if !field_near(it, a + it.offset, b + it.offset, epsilon) return false;
    return true;
}

// Whether two field values differ by at most `epsilon`.
field_near :: (f: *Field_Codec, a: *u8, b: *u8, epsilon: float) -> bool {
    if f.kind == .ARRAY {
        for 0..f.count - 1 {
            offset := it * f.element_stride;
            if !scalar_near(f, f.element, a + offset, b + offset, epsilon) return false;
        }

        return true;
    }

    return scalar_near(f, f.kind, a, b, epsilon);
}

// Whether two scalars differ by at most `epsilon` (integers must match exactly).
scalar_near :: (f: *Field_Codec, kind: Wire_Kind, a: *u8, b: *u8, epsilon: float) -> bool {
    if kind == {
        case .F32; return abs((<<cast(*float) a) - (<<cast(*float) b)) <= epsilon;
        case .QFLOAT; return abs((<<cast(*float) a) - (<<cast(*float) b)) <= epsilon;
        case .F64; return abs((<<cast(*float64) a) - (<<cast(*float64) b)) <= cast(float64) epsilon;
        case .QUAT3;
            p := <<cast(*Quat) a;
            q := <<cast(*Quat) b;

            return abs(p.x * q.x + p.y * q.y + p.z * q.z + p.w * q.w) >= 1 - epsilon;
        case .STRUCT; return struct_near(f.nested, a, b, epsilon);
        case; return scalar_equal(f, kind, a, b); // integers, strings and entities must match
    }
}
