#import "Basic";

// The element count and data pointer of the array at `pointer`, whose type is `info`. Works for fixed, resizable and view
// arrays alike.
//
// ```jai
// values := int.[4, 5, 6];
// count, data := get_array_count_and_data(*values, cast(*Type_Info_Array) type_info(type_of(values)));
// assert(count == 3 && (cast(*int) data).* == 4);
// ```
// Sources: [@apilatosba/vulkanjaiimguibackend, examples/imgui_inspector.jai:63], [@stuart-mouse/jai-any-hash-table, module.jai:175], [@lunatoid/rematch, modules/TM_JSON.jai:381]
get_array_count_and_data :: (pointer: *void, info: *Type_Info_Array) -> (count: s64, data: *void) {
    if info.array_type == .FIXED return info.array_count, pointer;
    view := cast(*Array_View_64) pointer;
    return view.count, view.data;
}

// The lowest and highest signed value that fits in `size_in_bytes` bytes (1, 2, 4 or 8).
//
// ```jai
// low, high := signed_integer_range_from_size(1);
// assert(low == -128 && high == 127);
// ```
// Sources: [@sjorsdonkers/toml-jai, src/deserialize.jai:252]
signed_integer_range_from_size :: (size_in_bytes: int) -> (low: s64, high: s64) #no_aoc {
    assert(size_in_bytes == 1 || size_in_bytes == 2 || size_in_bytes == 4 || size_in_bytes == 8);
    high := cast(s64) (cast(u64) 0x7fffffffffffffff >> (64 - size_in_bytes * 8));
    return -high - 1, high;
}

// The lowest and highest unsigned value that fits in `size_in_bytes` bytes (1, 2, 4 or 8).
//
// ```jai
// low, high := unsigned_integer_range_from_size(2);
// assert(low == 0 && high == 65535);
// ```
// Sources: [@sjorsdonkers/toml-jai, src/deserialize.jai:254]
unsigned_integer_range_from_size :: (size_in_bytes: int) -> (low: u64, high: u64) #no_aoc {
    assert(size_in_bytes == 1 || size_in_bytes == 2 || size_in_bytes == 4 || size_in_bytes == 8);
    return 0, 0xffffffffffffffff >> (64 - size_in_bytes * 8);
}

// Stores `value` at `pointer` as the integer type `info` describes, if it fits. Returns whether it did, and the lowest and
// highest value of that type.
//
// ```jai
// small: u8;
// ok := range_check_and_store(200, cast(*Type_Info_Integer) type_info(u8), *small);
// assert(ok && small == 200);
// ok = range_check_and_store(300, cast(*Type_Info_Integer) type_info(u8), *small);
// assert(!ok && small == 200);
// ```
// Sources: [@rluba/jai-postgres, module.jai:512], [@tsoding/markut, jai/modules/jaison/typed.jai:448], [@rluba/jaison, typed.jai:448]
range_check_and_store :: (value: $T, info: *Type_Info_Integer, pointer: *void) -> (success: bool, low: T, high: T) {
    #if T == u64 {
        lo, hi := unsigned_integer_range_from_size(info.runtime_size);
        if info.signed hi >>= 1;
        if value > hi return false, lo, hi;

        store_integer(pointer, info.runtime_size, value);

        return true, lo, hi;
    } else {
        if info.signed {
            lo, hi := signed_integer_range_from_size(info.runtime_size);
            if value < lo || value > hi return false, cast(T) lo, cast(T) hi;
            store_integer(pointer, info.runtime_size, cast,no_check(u64) value);
            return true, cast(T) lo, cast(T) hi;
        }

        lo, hi := unsigned_integer_range_from_size(info.runtime_size);
        if value < 0 || cast(u64) value > hi return false, cast(T) lo, cast,trunc(T) hi;

        store_integer(pointer, info.runtime_size, cast(u64) value);

        return true, cast(T) lo, cast,trunc(T) hi;
    }
}

// The member called `name` of a struct, or null. Unlike `get_field` in Basic it does not look inside `using` members.
//
// ```jai
// Point :: struct {
//     x: int;
//     y: int;
// }
// info := cast(*Type_Info_Struct) type_info(Point);
// assert(get_struct_field_info(info, "y") != null);
// assert(get_struct_field_info(info, "z") == null);
// ```
// Sources: [@psanan/jai_bandido, params.jai:96], [@churchianity/jaini, module.jai:406], [@valignatev/jai-on-linux, examples/xcb_opengl.jai:284]
get_struct_field_info :: (info: *Type_Info_Struct, name: string) -> *Type_Info_Struct_Member {
    for *member: info.members if member.name == name return member;
    return null;
}

// The member of the enum `T` called `name`, and whether there is one.
//
// ```jai
// Color :: enum {
//     RED;
//     GREEN;
//     BLUE;
// }
// value, found := enum_name_to_value(Color, "GREEN");
// assert(found && value == .GREEN);
// _, found = enum_name_to_value(Color, "PINK");
// assert(!found);
// ```
// Sources: [@valigo-2025-02-27-opengl-loader-library-jai-from-scratch, 3:01:20], [@grouflon/yae-jai, tools/aseprite.jai:166], [@stuart-mouse/jai-lsd, parse.jai:194]
enum_name_to_value :: ($T: Type, name: string) -> T, bool {
    info := cast(*Type_Info_Enum) type_info(T);
    for n, i: info.names if n == name return cast(T) info.values[i], true;
    return cast(T) 0, false;
}

// The name of an enum value, or an empty string when it matches no member.
//
// ```jai
// Color :: enum {
//     RED;
//     GREEN;
//     BLUE;
// }
// assert(enum_value_to_name(Color.BLUE) == "BLUE");
// ```
// Sources: [@petengine/petengine, source/common/debug.jai:789], [@stuart-mouse/lead-sheets, node.jai:114], [@4iwen/voxerra, engine/ui/node_properties.jai:709]
enum_value_to_name :: (e_value: $Enum) -> string {
    info := cast(*Type_Info_Enum) type_info(Enum);
    value := cast(s64) e_value;
    for v, i: info.values if v == value return info.names[i];
    return "";
}

// Reads the enum stored at `data`, whose type is `info`, as an `s64`.
//
// ```jai
// Level :: enum u8 {
//     LOW :: 3;
//     HIGH :: 9;
// }
// level := Level.HIGH;
// assert(get_enum_value(*level, cast(*Type_Info_Enum) type_info(Level)) == 9);
// ```
// Sources: [@apilatosba/vulkanjaiimguibackend, examples/imgui_inspector.jai:83], [@bsalmon842/bs_modules, ImGui_1_9/examples/imgui_inspector.jai:83], [@sjorsdonkers/toml-jai, src/serialize.jai:99]
get_enum_value :: (data: *void, info: *Type_Info_Enum) -> s64 {
    if info.internal_type.signed return get_s64_from_void_pointer(data, info.internal_type.runtime_size);
    return cast(s64) get_u64_from_void_pointer(data, info.internal_type.runtime_size);
}

// Stores `value` in the enum at `data`, whose type is `info`. The value is not checked against the members.
//
// ```jai
// Level :: enum u8 {
//     LOW :: 3;
//     HIGH :: 9;
// }
// level: Level;
// set_enum_value(*level, cast(*Type_Info_Enum) type_info(Level), 9);
// assert(level == .HIGH);
// ```
// Sources: [@apilatosba/vulkanjaiimguibackend, examples/imgui_inspector.jai:93], [@bsalmon842/bs_modules, ImGui_1_9/examples/imgui_inspector.jai:93], [@sjorsdonkers/toml-jai, src/deserialize.jai:119]
set_enum_value :: (data: *void, info: *Type_Info_Enum, value: s64) {
    store_integer(data, info.internal_type.runtime_size, cast,no_check(u64) value);
}

// Reads text into the value `any` points to: a bool (`true` or `false`), an integer, a float, a quoted string or an enum
// member name. Returns whether it worked; the value is left alone when it did not. The number must fit the type.
//
// ```jai
// count: u8;
// assert(set_value_from_string(count, "200"));
// assert(count == 200);
// assert(!set_value_from_string(count, "300"));
// ```
// Sources: [@jblow-stream-2019-01-29-big-compiler-refactor, 2:44:46], [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 3:35:56], [@jblow-stream-value, 0:04:00]
set_value_from_string :: (any: Any, text: string) -> bool {
    cursor := text;
    return set_value_from_string(any, *cursor);
}

// Like the string form, and moves `text` past what it read so the next value can follow.
// Sources: [@jblow-stream-2019-01-29-big-compiler-refactor, 2:44:46], [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 3:35:56], [@jblow-stream-value, 0:04:00]
set_value_from_string :: (any: Any, text: *string) -> bool {
    info := any.type;
    pointer := any.value_pointer;

    if info.type == .BOOL {
        if text.count >= TRUE_TEXT.count && S.begins_with(text.*, TRUE_TEXT) {
            (cast(*bool) pointer).* = true;
            advance(text, TRUE_TEXT.count);
            return true;
        }

        if text.count >= FALSE_TEXT.count && S.begins_with(text.*, FALSE_TEXT) {
            (cast(*bool) pointer).* = false;
            advance(text, FALSE_TEXT.count);
            return true;
        }

        return false;
    }

    if info.type == .INTEGER && info.runtime_size == 16 {
        integer := cast(*Type_Info_Integer) info;

        if integer.signed {
            value, ok, rest := string_to_int(text.*, 10, s128);
            if !ok return false;

            (cast(*s128) pointer).* = value;
            text.* = rest;
        } else {
            value, ok, rest := string_to_int(text.*, 10, u128);
            if !ok return false;

            (cast(*u128) pointer).* = value;
            text.* = rest;
        }

        return true;
    }

    if info.type == .INTEGER {
        integer := cast(*Type_Info_Integer) info;
        if integer.signed {
            value, ok, rest := string_to_int(text.*, 10, s64);
            if !ok return false;

            text.* = rest;
            stored := range_check_and_store(value, integer, pointer);

            return stored;
        }

        value, ok, rest := string_to_int(text.*, 10, u64);
        if !ok return false;

        text.* = rest;
        stored := range_check_and_store(value, integer, pointer);

        return stored;
    }

    if info.type == .FLOAT {
        value, ok, rest := string_to_float64(text.*);
        if !ok return false;

        if info.runtime_size == 4 {
            (cast(*float32) pointer).* = cast(float32) value;
        } else if info.runtime_size == 8 {
            (cast(*float64) pointer).* = value;
        } else return false;

        text.* = rest;

        return true;
    }

    if info.type == .STRING {
        input := eat_spaces(text.*);
        if input.count == 0 || input[0] != #char "\"" return false;

        end := S.find_index_from_left(input, cast(u8) 34, 1);
        if end < 0 return false;

        (cast(*string) pointer).* = copy_string(S.slice(input, 1, end - 1));
        text.* = S.slice(input, end + 1, input.count);

        return true;
    }

    if info.type == .ENUM {
        token, ok := S.parse_token(text);
        if !ok return false;

        enumeration := cast(*Type_Info_Enum) info;
        for name, i: enumeration.names if name == token {
            set_enum_value(pointer, enumeration, enumeration.values[i]);
            return true;
        }
    }

    return false;
}

#scope_module
S :: #import "String";

#scope_file

TRUE_TEXT :: "true";
FALSE_TEXT :: "false";

store_integer :: (pointer: *void, size: s64, value: u64) {
    if size == 1 {
        (cast(*u8) pointer).* = cast,trunc(u8) value;
    } else if size == 2 {
        (cast(*u16) pointer).* = cast,trunc(u16) value;
    } else if size == 4 {
        (cast(*u32) pointer).* = cast,trunc(u32) value;
    } else {
        assert(size == 8);
        (cast(*u64) pointer).* = value;
    }
}
