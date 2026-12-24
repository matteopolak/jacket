// The member of the struct `info` that is a [Formatter] included with `#as using`, or null. Such a
// struct is printed by that formatter's settings.
// Sources: [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:13:20], [@jblow-stream-2019-09-04-compiler-programming-intrinsics-memcpy-memset, 0:26:20], [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 2:43:34]
isFormatter :: (info: *Type_Info_Struct) -> *Type_Info_Struct_Member {
    for *member: info.members {
        if member.type == type_info(Formatter) && (member.flags & .AS) != 0 return member;
    }

    return null;
}

// Appends the spaces for the current nesting depth of a struct printed with `format`.
// Sources: [@dlandahl/theos-2, kernel/modules/Bitfield.jai:189]
append_indentation :: (builder: *String_Builder, format: *FormatStruct) {
    style := formatter_style();
    formatter_repeat(builder, 32, cast(s64) style.indentation_depth * cast(s64) format.indentation_width);
}

// Prints the struct at `base_pointer`, of type `info`, to `builder` as `print` does. With no
// `format` it uses the context's default struct format.
//
// ```jai
// Point :: struct {
//     x: int;
//     y: int;
// }
// p := Point.{ 1, 2 };
// builder: String_Builder;
// defer free_buffers(*builder);
// append_struct_info(*builder, type_info(Point), *p);
// text := builder_to_string(*builder,, temp);
// assert(text == tprint("%", p));
// ```
// Sources: [@jblow-2015-05-08-replacing-printf-part-3, 1:55:48], [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 2:38:13], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:23:04]
append_struct_info :: (builder: *String_Builder, info: *Type_Info_Struct, base_pointer: *void, format: *FormatStruct = null) {
    style := formatter_style();
    selected := style.default_format_struct;

    if format selected = format.*;

    nesting: Print_Nesting;

    render_struct(builder, info, base_pointer, selected, style, *nesting);
}

// Prints the array in `any`, of type `info_array`, to `builder` with `format`, as `print` does.
//
// - may_be_uninitialized: print an array whose data pointer may be garbage as its count alone.
// Sources: [@jblow-stream-2025-03-17-documentholio, 1:44:02], [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 2:38:13], [@jblow-stream-2022-09-11-compiler-ez-claps, 0:49:10]
print_array :: (builder: *String_Builder, any: Any, info_array: *Type_Info_Array, format: FormatArray, may_be_uninitialized := false) {
    nesting: Print_Nesting;

    render_array(builder, any, info_array, format, may_be_uninitialized, formatter_style(), *nesting);
}

#scope_module
render_struct_format :: (builder: *String_Builder, format: FormatStruct, style: *Print_Style, nesting: *Print_Nesting) {
    value := format.value;
    if !value.type || !value.value_pointer {
        append(builder, "(null Any)");
        return;
    }

    if value.type.type == .POINTER {
        value.type = (cast(*Type_Info_Pointer) value.type).pointer_to;
        value.value_pointer = (cast(**void) value.value_pointer).*;
        if !value.value_pointer {
            append(builder, "null");
            return;
        }
    }

    if !value.type || value.type.type != .STRUCT {
        formatter_error(style, "FormatStruct requires a struct or pointer to struct");
        append(builder, "error");
        return;
    }

    render_struct(builder, cast(*Type_Info_Struct) value.type, value.value_pointer, format, style, nesting);
}

render_struct :: (builder: *String_Builder, info: *Type_Info_Struct, base: *void, format: FormatStruct, style: *Print_Style, nesting: *Print_Nesting) {
    assert(base != null);

    if (info.textual_flags & .UNION_IS_TAGGED) != 0 {
        render_tagged_union(builder, info, base, style, nesting);
        return;
    }

    // A union's members share storage, so none of them can be read without knowing which is live.
    if (info.textual_flags & .UNION) != 0 {
        append(builder, "(untagged union)");
        return;
    }

    count: s64;
    for *member: info.members if printable_member(member) count += 1;

    long_form := format.use_long_form_if_more_than_this_many_members < 0 || count > format.use_long_form_if_more_than_this_many_members;
    lines := long_form && format.use_newlines_if_long_form && count > 0;

    // Structs nested inside this one print with the same settings for as many levels as `recursive_long_form_depth` allows.
    old_default := style.default_format_struct;

    defer style.default_format_struct = old_default;

    if format.recursive_long_form_depth != 0 {
        nested := format;
        if nested.recursive_long_form_depth > 0 nested.recursive_long_form_depth -= 1;
        style.default_format_struct = nested;
    }

    if format.draw_type_name render_type(builder, info, false, style);

    append(builder, format.begin_string);
    old_depth := style.indentation_depth;
    old_flags := style.state_flags;

    style.state_flags = .INSIDE_DATA_STRUCTURE_PRINTING;

    defer {
        style.indentation_depth = old_depth;
        style.state_flags = old_flags;
    }

    if lines {
        append(builder, cast(u8) 10);
        style.indentation_depth += 1;
    }

    printed: s64;

    for *member: info.members {
        if !printable_member(member) continue;

        if long_form {
            if lines formatter_repeat(builder, 32, cast(s64) style.indentation_depth * cast(s64) format.indentation_width);
            append(builder, member.name);
            append(builder, format.separator_between_name_and_value);
        } else if printed > 0 append(builder, format.short_form_separator_between_fields);

        value := Any.{ member.type, cast(*u8) base + member.offset_in_bytes };

        render_item(builder, value, true, false, style, nesting);
        if long_form append(builder, format.long_form_separator_between_fields);
        if lines append(builder, cast(u8) 10);

        printed += 1;
        if builder.failed break;
    }

    style.indentation_depth = old_depth;
    if lines formatter_repeat(builder, 32, cast(s64) old_depth * cast(s64) format.indentation_width);

    append(builder, format.end_string);
}

render_array :: (builder: *String_Builder, any: Any, info: *Type_Info_Array, format: FormatArray, may_be_uninitialized: bool, style: *Print_Style, nesting: *Print_Nesting) {
    assert(any.value_pointer != null && info.element_type != null);
    count := info.array_count;
    data := cast(*u8) any.value_pointer;

    if info.array_type != .FIXED {
        view := cast(*Array_View_64) any.value_pointer;
        count = view.count;
        data = view.data;
    }

    assert(count >= 0 && (data != null || count == 0), "invalid array representation");

    element := formatter_base_type(info.element_type).type;
    // Only a view's or a resizable array's elements can lead back here, and only ones that hold other values.
    follows := info.array_type != .FIXED && (element == .STRUCT || element == .ARRAY || element == .ANY);

    if follows && !follow_value(builder, nesting) return;

    defer if follows nesting.follows -= 1;

    emitted := count;
    if format.stop_printing_after_this_many_elements >= 0 emitted = min(emitted, format.stop_printing_after_this_many_elements);

    old_flags := style.state_flags;

    style.state_flags = .INSIDE_DATA_STRUCTURE_PRINTING;
    defer style.state_flags = old_flags;
    append(builder, format.begin_string);

    for index: 0..emitted - 1 {
        item := Any.{ info.element_type, data + index * info.element_type.runtime_size };
        render_item(builder, item, true, may_be_uninitialized, style, nesting);
        if index + 1 < emitted || format.draw_separator_after_last_element append(builder, format.separator);
        if builder.failed break;
    }

    if count > emitted {
        append(builder, format.printing_stopped_early_string);
    }

    append(builder, format.end_string);
}

#scope_file
render_tagged_union :: (builder: *String_Builder, info: *Type_Info_Struct, base: *void, style: *Print_Style, nesting: *Print_Nesting) {
    assert(info.members.count > 0, "tagged union requires a discriminator");
    tag := info.members[0];
    tag_type := formatter_base_type(tag.type);

    assert(tag_type != null);
    if tag_type.type == .ENUM tag_type = (cast(*Type_Info_Enum) tag_type).internal_type;

    assert(tag_type != null && (tag_type.type == .INTEGER || tag_type.type == .TYPE), "unsupported tagged union discriminator");
    bits := get_u64_from_void_pointer(cast(*u8) base + tag.offset_in_bytes, tag_type.runtime_size);
    mask: u64 = 0xffffffffffffffff;

    if tag_type.runtime_size < 8 mask = ((cast(u64) 1) << (tag_type.runtime_size * 8)) - 1;

    selected: s64 = -1;

    for binding: info.tagged_union_bindings {
        if (binding.constant_value & mask) == bits {
            selected = binding.member_index;
            break;
        }
    }

    append(builder, "{");
    render_item(builder, Any.{ tag.type, cast(*u8) base + tag.offset_in_bytes }, false, false, style, nesting);

    // A tag with no member, such as the zero of a union just declared, has no value to show.
    if selected >= 0 {
        assert(selected > 0 && selected < info.members.count, "invalid tagged union member binding");
        member := info.members[selected];

        append(builder, ", ");
        render_item(builder, Any.{ member.type, cast(*u8) base + member.offset_in_bytes }, false, false, style, nesting);
    }

    append(builder, "}");
}

printable_member :: (member: *Type_Info_Struct_Member) -> bool {
    assert(member.type != null);
    return member.type.runtime_size > 0 && (member.flags & (.CONSTANT | .IMPORTED | .OVERLAY)) == 0;
}
