// Reflection over component types: which members the inspector shows, as what, and how a value is
// read and written as bytes. The inspector, the render and physics settings panes and the theme
// editor all edit through this one description, so they all get undo for free.

// How a member is edited.
Field_Kind :: enum u8 {
    NONE; // not editable here: shown read-only as text
    HEADER; // a nested struct: its members follow, one level deeper
    BOOL;
    INT;
    FLOAT;
    ENUM; // a drop-down
    FLAGS; // an `enum_flags`: one check box per flag
    VECTOR2;
    VECTOR3;
    VECTOR4;
    QUATERNION; // shown and edited as Euler degrees
    COLOR; // a `Color`: a swatch that opens the colour picker
    STRING;
    ENTITY; // an entity reference
    COMPONENT; // a `Component_Handle(T)`: an entity that has a `T`
    HANDLE; // an asset handle (shown by name)
    FONT; // a `string` marked `@font`: a font family, chosen from a list
}

// One editable member of a component (or of any struct): where it sits and how to show it.
Field :: struct {
    name: string; // the member's name; nested members have their parent's name in front: "stats.health"
    label: string; // the last part of the name
    kind: Field_Kind;
    offset: s64; // from the start of the component
    size: s64;
    type: *Type_Info;
    depth: s32; // how deeply nested
    has_range: bool; // `@range(low,high)`: a slider between them
    low: float;
    high: float;
    signed: bool; // INT
    enum_info: *Type_Info_Enum; // ENUM and FLAGS
    component: s32 = -1; // COMPONENT: the id of the component type the reference needs
}

// Where a value being edited lives: a component of an entity, found again on every access because
// component storage moves, or a plain struct the editor owns (settings, the theme).
Edit_Target :: struct {
    entity: Entity; // a component target: the owner
    component: s32; // and the component's id
    raw: *u8; // a raw target: the struct itself (it must outlive the editor)
    label: string; // names the edit in the undo history ("Camera.fov")
}

// A target for a component of an entity.
component_target :: (e: Entity, component: s32) -> Edit_Target {
    return .{ entity = e, component = component };
}

// A target for a struct the editor owns, such as the render settings.
raw_target :: (data: *void, label: string) -> Edit_Target {
    return .{ raw = cast(*u8) data, label = label };
}

// The first byte of the value a target names, or null when the entity or component is gone.
target_base :: (game: *Game, target: Edit_Target) -> *u8 {
    if target.raw return target.raw;
    return component_pointer(*game.world, target.entity, target.component);
}

// Whether a component type is listed in the inspector: not `@Hidden`, not a tag.
is_inspectable :: (info: *Component_Info) -> bool {
    return !(info.flags & .HIDDEN);
}

// Whether a member is left out of the inspector (`@hidden`, `@transient`, constants).
is_hidden_member :: (member: *Type_Info_Struct_Member) -> bool {
    if member.flags & .CONSTANT || member.flags & .OVERLAY return true;
    return member_has_note(member, "hidden") || member_has_note(member, "Hidden");
}

// The editable members of a struct, flattened: a nested struct gives a HEADER and then its own
// members one level deeper. Offsets are from the start of the outermost struct. The list is made
// with `allocator`; free it with `array_free`.
//
// ```jai
// fields := struct_fields(type_info(Camera));
// defer array_free(fields);
// fov := find_field(fields, "fov");
// assert(fov != null && fov.kind == .FLOAT && fov.has_range && fov.high == 150);
// ```
struct_fields :: (info: *Type_Info_Struct, allocator := Allocator.{}) -> [..] Field {
    fields: [..] Field;
    if allocator.proc fields.allocator = allocator;
    collect_fields(info, 0, 0, "", *fields);
    return fields;
}

// The field with this full name ("fov", "stats.health"), or null.
find_field :: (fields: [] Field, name: string) -> *Field {
    for *fields if it.name == name return it;
    return null;
}

// What editing control a type gets.
field_kind_of :: (member: *Type_Info_Struct_Member) -> Field_Kind {
    type := member.type;

    if type == type_info(Color) return .COLOR;

    if type == cast(*Type_Info) Vec3 return .VECTOR3;
    if type == cast(*Type_Info) Vec4 return .VECTOR4;

    if type == cast(*Type_Info) Vec2 return .VECTOR2;
    if type == cast(*Type_Info) Quat return .QUATERNION;
    if type == cast(*Type_Info) Entity return .ENTITY;
    if component_ref_target(type) return .COMPONENT;
    if type == cast(*Type_Info) Mesh_Handle || type == cast(*Type_Info) Texture_Handle || type == cast(*Type_Info) Material_Handle || type == cast(*Type_Info) Audio_Handle return .HANDLE;

    if type.type == {
        case .BOOL; return .BOOL;
        case .INTEGER; return .INT;
        case .FLOAT; return .FLOAT;
        case .STRING;
            if member_has_note(member, "font") return .FONT;

            return .STRING;
        case .ENUM;
            if (cast(*Type_Info_Enum) type).enum_type_flags & .FLAGS return .FLAGS;

            return .ENUM;
        case .STRUCT; return .HEADER;
        case; return .NONE;
    }
}

// The members of `info`, appended to `fields` (see `struct_fields`).
collect_fields :: (info: *Type_Info_Struct, base: s64, depth: s32, prefix: string, fields: *[..] Field) {
    if depth > 6 return;

    for *member: info.members {
        if is_hidden_member(member) continue;

        kind := field_kind_of(member);
        field := Field.{ kind = kind, offset = base + member.offset_in_bytes, size = member.type.runtime_size, type = member.type, depth = depth };
        field.label = member.name;
        // Nested names are interned: fields outlive the frame in widgets.
        field.name = ifx prefix.count then intern(tprint("%.%", prefix, member.name)) else member.name;

        low, high, has := member_range(member);

        field.has_range = has;
        field.low = low;
        field.high = high;

        if kind == .INT field.signed = (cast(*Type_Info_Integer) member.type).signed;

        if kind == .ENUM || kind == .FLAGS field.enum_info = cast(*Type_Info_Enum) member.type;

        if kind == .COMPONENT field.component = component_info_of(cast(Type) component_ref_target(member.type)).id;

        // A non-struct type with no editor: show it, but only as text.
        if kind == .NONE && member.type.type != .STRUCT {
            array_add(fields, field);
            continue;
        }

        array_add(fields, field);

        if kind == .HEADER {
            collect_fields(cast(*Type_Info_Struct) member.type, field.offset, depth + 1, field.name, fields);
        }
    }
}

// Reads an INT or FLOAT field as a number.
read_number :: (field: Field, base: *u8) -> float64 {
    p := base + field.offset;

    if field.kind == .FLOAT {
        if field.size == 8 return (cast(*float64) p).*;
        return cast(float64) (cast(*float32) p).*;
    }

    if field.size == 1 return ifx field.signed then cast(float64) (cast(*s8) p).* else cast(float64) (cast(*u8) p).*;
    if field.size == 2 return ifx field.signed then cast(float64) (cast(*s16) p).* else cast(float64) (cast(*u16) p).*;
    if field.size == 4 return ifx field.signed then cast(float64) (cast(*s32) p).* else cast(float64) (cast(*u32) p).*;

    return ifx field.signed then cast(float64) (cast(*s64) p).* else cast(float64) (cast(*u64) p).*;
}

// Writes a number into an INT or FLOAT field (integers are rounded).
write_number :: (field: Field, base: *u8, value: float64) {
    p := base + field.offset;

    if field.kind == .FLOAT {
        if field.size == 8 {
            (cast(*float64) p).* = value;
        } else {
            (cast(*float32) p).* = cast(float32) value;
        }

        return;
    }

    rounded := cast(s64) floor(value + 0.5);

    if field.size == 1 {
        (cast(*s8) p).* = cast(s8) rounded;
    } else if field.size == 2 {
        (cast(*s16) p).* = cast(s16) rounded;
    } else if field.size == 4 {
        (cast(*s32) p).* = cast(s32) rounded;
    } else {
        (cast(*s64) p).* = rounded;
    }
}

// The raw integer value of an enum or enum_flags field.
read_enum_value :: (field: Field, base: *u8) -> s64 {
    p := base + field.offset;
    signed := field.enum_info.internal_type.signed;

    if field.size == 1 return ifx signed then cast(s64) (cast(*s8) p).* else cast(s64) (cast(*u8) p).*;
    if field.size == 2 return ifx signed then cast(s64) (cast(*s16) p).* else cast(s64) (cast(*u16) p).*;
    if field.size == 4 return ifx signed then cast(s64) (cast(*s32) p).* else cast(s64) (cast(*u32) p).*;

    return (cast(*s64) p).*;
}

// Writes the raw integer value of an enum or enum_flags field.
write_enum_value :: (field: Field, base: *u8, value: s64) {
    p := base + field.offset;

    if field.size == 1 {
        (cast(*u8) p).* = cast(u8) value;
    } else if field.size == 2 {
        (cast(*u16) p).* = cast(u16) value;
    } else if field.size == 4 {
        (cast(*u32) p).* = cast(u32) value;
    } else {
        (cast(*s64) p).* = value;
    }
}

// The name of an enum value, or its number when it has none.
enum_value_name :: (info: *Type_Info_Enum, value: s64) -> string {
    for info.values if it == value return info.names[it_index];
    return tprint("%", value);
}

// A field's value as short text for read-only display and for search.
field_text :: (game: *Game, field: Field, base: *u8) -> string {
    p := base + field.offset;

    if #complete field.kind == {
        case .BOOL; return ifx (cast(*bool) p).* then "true" else "false";
        case .INT; return tprint("%", cast(s64) read_number(field, base));
        case .FLOAT; return tprint("%", cast(float) read_number(field, base));
        case .ENUM; return enum_value_name(field.enum_info, read_enum_value(field, base));
        case .FLAGS; return tprint("0x%", formatInt(read_enum_value(field, base), base = 16));
        case .VECTOR2;
            v := (cast(*Vec2) p).*;

            return tprint("(%, %)", v.x, v.y);
        case .VECTOR3;
            v := (cast(*Vec3) p).*;

            return tprint("(%, %, %)", v.x, v.y, v.z);
        case .VECTOR4;
            v := (cast(*Vec4) p).*;

            return tprint("(%, %, %, %)", v.x, v.y, v.z, v.w);
        case .COLOR; return color_hex((cast(*Color) p).*);
        case .QUATERNION;
            v := (cast(*Quat) p).*;

            return tprint("(%, %, %, %)", v.x, v.y, v.z, v.w);
        case .FONT; #through;
        case .STRING; return (cast(*string) p).*;
        case .ENTITY; #through;
        case .COMPONENT;
            e := (cast(*Entity) p).*;
            if !is_valid(e) return "none";

            return tprint("% (#%)", name_of(*game.world, e), e.index);
        case .HANDLE;
            h := (cast(*Mesh_Handle) p).*; // every handle is an index and a generation

            return ifx is_valid(h) then tprint("asset #%", h.index) else "none";
        case .NONE; #through;
        case .HEADER; return "";
    }
}

// The Euler angles of a quaternion in degrees: pitch, yaw, roll.
quat_to_degrees :: (q: Quat) -> Vec3 {
    pitch, yaw, roll := quat_to_euler(q);
    return .{ degrees(pitch), degrees(yaw), degrees(roll) };
}

// A quaternion from Euler degrees (pitch, yaw, roll).
quat_from_degrees :: (euler: Vec3) -> Quat {
    return quat_euler(radians(euler.x), radians(euler.y), radians(euler.z));
}

// The bytes of a value, as a slice of the value itself.
bytes_of :: (value: *$T) -> [] u8 {
    result: [] u8;
    result.data = cast(*u8) value;
    result.count = size_of(T);
    return result;
}
