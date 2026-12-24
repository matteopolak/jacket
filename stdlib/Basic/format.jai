// Reads an unsigned integer of `size_in_bytes` (1, 2, 4 or 8) from `pointer`.
// Sources: [@stuart-mouse/jai-gon, serialize.jai:107]
get_u64_from_void_pointer :: (pointer: *void, size_in_bytes: int) -> u64 {
    if size_in_bytes == 1 return (cast(*u8) pointer).*;
    if size_in_bytes == 2 return (cast(*u16) pointer).*;
    if size_in_bytes == 4 return (cast(*u32) pointer).*;

    assert(size_in_bytes == 8);

    return (cast(*u64) pointer).*;
}

// Reads a signed integer of `size_in_bytes` (1, 2, 4 or 8) from `pointer`, sign-extended.
// Sources: [@dmitrii-konarev/vk-engine, Source/Core/API/serialize_deserialize.jai:269]
get_s64_from_void_pointer :: (pointer: *void, size_in_bytes: int) -> s64 {
    if size_in_bytes == 1 return (cast(*s8) pointer).*;
    if size_in_bytes == 2 return (cast(*s16) pointer).*;
    if size_in_bytes == 4 return (cast(*s32) pointer).*;

    assert(size_in_bytes == 8);

    return (cast(*s64) pointer).*;
}

// Appends one value to `builder` the way `print` writes a `%`. Useful in a procedure that takes an `Any`.
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// n := 12;
// print_item_to_builder(*builder, n);
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "12");
// ```
// A value that reaches itself through a view or an `Any` ends: past 32 of them in a row it prints as `...`.
// Sources: [@tsoding/markut, jai/modules/jaison/generic.jai:163], [@sjorsdonkers/toml-jai, src/serialize.jai:210], [@rluba/jaison, generic.jai:163]
print_item_to_builder :: (builder: *String_Builder, item: Any, inside_struct_or_array := true) {
    nesting: Print_Nesting;

    render_item(builder, item, inside_struct_or_array, false, formatter_style(), *nesting);
}

#scope_module
// How far inside one printed value the formatter is. A value can reach itself through a view or an `Any`, so past
// `PRINT_FOLLOW_LIMIT` of them in a row the next prints as `...`. From then on every one prints so, at any depth: a
// value that reaches itself along two ways would otherwise take `2^PRINT_FOLLOW_LIMIT` steps. The limit is small
// enough for an `Extensions/Io` fiber's default stack.
Print_Nesting :: struct {
    follows: s32;
    cut: bool;
}

PRINT_FOLLOW_LIMIT :: 32;

// Counts one more view or `Any` and returns true, after which the caller takes it off `nesting.follows`; or writes
// `...` and returns false.
follow_value :: (builder: *String_Builder, nesting: *Print_Nesting) -> bool {
    if nesting.cut || nesting.follows >= PRINT_FOLLOW_LIMIT {
        nesting.cut = true;
        append(builder, "...");
        return false;
    }

    nesting.follows += 1;

    return true;
}

// The index of the low word when a 16-byte scalar (`s128`, `u128`, `float128`, a padded x87
// `long double`) is read as two `u64`s: the first on a little-endian machine, the second on a
// big-endian one.
LOW_WORD_OF_16 :: ifx ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64 then 1 else 0;

formatter_base_type :: (info: *Type_Info) -> *Type_Info {
    current := info;
    slow := info;
    move_slow := false;

    while current && current.type == .VARIANT {
        current = (cast(*Type_Info_Variant) current).variant_of;
        assert(current != null && current != slow, "invalid variant descriptor");
        if move_slow slow = (cast(*Type_Info_Variant) slow).variant_of;
        move_slow = !move_slow;
    }

    return current;
}

// Most items hold no others. They go straight to `render_leaf`, which spares each the call in between.
render_item :: (builder: *String_Builder, item: Any, inside: bool, may_be_uninitialized: bool, style: *Print_Style, nesting: *Print_Nesting) #expand {
    value := item;

    if value.type && value.value_pointer && value.type.type != .STRUCT && value.type.type != .ARRAY && value.type.type != .ANY {
        render_leaf(builder, value, inside, may_be_uninitialized, style, nesting);
    } else {
        render_nested(builder, value, inside, may_be_uninitialized, style, nesting);
    }
}

render_nested :: (builder: *String_Builder, item: Any, inside: bool, may_be_uninitialized: bool, style: *Print_Style, nesting: *Print_Nesting) {
    info := item.type;
    if !info && !item.value_pointer {
        append(builder, "Any.{}");
        return;
    }

    if !info {
        context.assertion_failed(#location(), "cannot format an Any without type metadata");
        return;
    }

    if !item.value_pointer && info.runtime_size > 0 {
        context.assertion_failed(#location(), "cannot format an Any without payload storage");
        return;
    }

    // What holds other values is rendered here, so that a level of nesting costs as little stack as it can: a value that
    // reaches itself is followed `PRINT_FOLLOW_LIMIT` deep, on a fiber's stack too.
    formatting := !inside && (info == type_info(FormatStruct) || info == type_info(FormatArray) || info == type_info(FormatInt) || info == type_info(FormatFloat));

    if !formatting {
        if info.type == .STRUCT {
            if formatter_struct_callback(builder, item, style) return;
            render_struct(builder, cast(*Type_Info_Struct) info, item.value_pointer, style.default_format_struct, style, nesting);
            return;
        }

        if info.type == .ARRAY {
            render_array(builder, item, cast(*Type_Info_Array) info, style.default_format_array, may_be_uninitialized, style, nesting);
            return;
        }

        if info.type == .ANY {
            nested := (cast(*Any) item.value_pointer).*;

            assert(nested.type != info || nested.value_pointer != item.value_pointer, "an Any cannot contain itself");
            if !follow_value(builder, nesting) return;

            render_item(builder, nested, inside, may_be_uninitialized, style, nesting);
            nesting.follows -= 1;

            return;
        }
    }

    render_leaf(builder, item, inside, may_be_uninitialized, style, nesting);
}

// What `render_nested` hands on too: everything that is not itself a struct, an array or an `Any`.
render_leaf :: (builder: *String_Builder, item: Any, inside: bool, may_be_uninitialized: bool, style: *Print_Style, nesting: *Print_Nesting) {
    info := item.type;

    // Integers and strings are the most common items, so they are dispatched first.
    if info.type == .INTEGER {
        format := style.default_format_int;
        format.value = item;
        print_integer(builder, format);

        return;
    }

    if info.type == .STRING {
        text := (cast(*string) item.value_pointer).*;

        if inside {
            append(builder, cast(u8) 34);

            for byte: text {
                if byte == 10 append(builder, "\\n");
                else append(builder, byte);
            }

            append(builder, cast(u8) 34);
        } else append(builder, text);

        return;
    }

    if !inside && info == type_info(FormatInt) {
        print_integer(builder, (cast(*FormatInt) item.value_pointer).*);
        return;
    }

    if !inside && info == type_info(FormatFloat) {
        print_float(builder, (cast(*FormatFloat) item.value_pointer).*);
        return;
    }

    if !inside && info == type_info(FormatStruct) {
        render_struct_format(builder, (cast(*FormatStruct) item.value_pointer).*, style, nesting);
        return;
    }

    if !inside && info == type_info(FormatArray) {
        format := (cast(*FormatArray) item.value_pointer).*;
        value := format.value;

        if !value.type || !value.value_pointer {
            append(builder, "(null Any)");
            return;
        }

        assert(value.type.type == .ARRAY, "FormatArray requires an array value");
        render_array(builder, value, cast(*Type_Info_Array) value.type, format, may_be_uninitialized, style, nesting);

        return;
    }

    if info.type == .FLOAT {
        format := style.default_format_float;
        format.value = item;
        print_float(builder, format);
        return;
    }

    if info.type == .BOOL {
        if (cast(*bool) item.value_pointer).* append(builder, "true");
        else append(builder, "false");
        return;
    }

    if info.type == .VARIANT {
        if formatter_struct_callback(builder, item, style) return;

        target := (cast(*Type_Info_Variant) info).variant_of;

        assert(target != null && target != info, "invalid variant descriptor");
        render_item(builder, Any.{ target, item.value_pointer }, inside, may_be_uninitialized, style, nesting);

        return;
    }

    if info.type == .POINTER || info.type == .PROCEDURE {
        pointer := (cast(**void) item.value_pointer).*;
        if !pointer {
            append(builder, "null");
            return;
        }

        if info.type == .POINTER {
            target := (cast(*Type_Info_Pointer) info).pointer_to;
            if target && target.type == .STRUCT && formatter_struct_callback(builder, item, style) return;
        }

        if info.type == .PROCEDURE append(builder, "procedure 0x");

        print_u64_base_n(builder, cast(u64) pointer, style.default_format_absolute_pointer);

        return;
    }

    if info.type == .ENUM {
        render_enum(builder, item, cast(*Type_Info_Enum) info, style);
        return;
    }

    if info.type == .TYPE {
        named := (cast(**Type_Info) item.value_pointer).*;
        if !named append(builder, "void");
        else render_type(builder, named, false, style);
        return;
    }

    if info.type == .VOID {
        append(builder, "void");
        return;
    }

    if info.type == .CODE {
        append(builder, "Code");
        return;
    }

    if info.type == .OVERLOAD_SET {
        append(builder, "(procedure overloads)");
        return;
    }

    assert(false, "unsupported reflected value kind");
}

// The index of the first '%' or escaped percent (byte 31) of `format` at or after `start`, or its count.
literal_end :: (format: string, start: s64) -> s64 #no_aoc {
    ONES :: 0x0101010101010101;
    HIGH_BITS :: 0x8080808080808080;

    at := start;

    // Eight bytes a turn while neither byte is among them. `(x - ONES) & ~x & HIGH_BITS` is nonzero exactly when `x` has a
    // zero byte.
    while format.count - at >= 8 {
        word: u64;

        memcpy(*word, format.data + at, 8);

        percents := word ^ (ONES * #char "%");
        escapes := word ^ (ONES * 31);

        if (((percents - ONES) & ~percents) | ((escapes - ONES) & ~escapes)) & HIGH_BITS break;

        at += 8;
    }

    while at < format.count {
        byte := format.data[at];
        if byte == #char "%" || byte == 31 break;
        at += 1;
    }

    return at;
}

#scope_export
// Appends text to `builder` as `format_string` describes, and returns whether it worked. Each `%` takes
// the next of `args` and writes it in its default form; `%1`, `%2`, ... pick an argument by position.
// A format with too few arguments logs an error. Returns `false` if the builder ran out of memory.
//
// ```jai
// builder: String_Builder;
// print_to_builder(*builder, "% + % = %", 1, 2, 3);
// result := builder_to_string(*builder);
// defer free(result);
// assert(result == "1 + 2 = 3");
// ```
// Sources: [@jblow-stream-2025-03-17-documentholio, 0:24:18], [@jblow-stream-2022-02-24-compilermas, 0:14:31], [@jblow-stream-2021-07-21-discussion-about-notes, 1:24:13]
print_to_builder :: (builder: *String_Builder, format_string: string, args: ..Any) -> bool {
    arg: s64;
    cursor: s64;
    style := formatter_style();

    while cursor < format_string.count {
        // Literal text up to the next '%' (37) or escaped percent (31) is appended in one piece.
        run_end := literal_end(format_string, cursor);

        if run_end > cursor {
            append(builder, format_string.data + cursor, run_end - cursor);
            cursor = run_end;
            if builder.failed break;
            continue;
        }

        byte := format_string[cursor];

        cursor += 1;

        if byte == 31 {
            append(builder, cast(u8) 37);
            continue;
        }

        if byte == #char "%" {
            if cursor < format_string.count && is_digit(format_string[cursor]) {
                end, index := parse_number(format_string, cursor);
                if index == 0 && end - cursor >= 2 {
                    cursor = end;
                    continue;
                }

                cursor = end;
                if index != 0 arg = index - 1;
            }

            if arg >= args.count {
                formatter_error(style, "format argument index is out of range");
                arg = 0;
                continue;
            }

            nesting: Print_Nesting;

            render_item(builder, args[arg], false, false, style, *nesting);
            arg += 1;
        }

        if builder.failed break;
    }

    return !builder.failed;
} @PrintLike @Opens

// Whether `c` is an ASCII digit, `0` to `9`.
// Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:34:27]
my_is_digit :: (c: s64) -> bool {
    return c >= #char "0" && c <= #char "9";
}

// Reads the decimal digits of `s` from `cursor` and returns the index after them and their value.
// A value too large for `s64` saturates at its maximum. With no digit at `cursor` the result is
// `cursor, 0`.
//
// ```jai
// end, value := parse_number("x=42;", 2);
// assert(end == 4 && value == 42);
// ```
// Sources: [@stuart-mouse/lead-sheets, node.jai:360], [@stuart-mouse/jai-gon, examples/test.jai:37], [@kujukuju/jaiwasmgl, plugin/wasm.jai:267]
parse_number :: (s: string, cursor: s64) -> (end_cursor: s64, sum: s64) {
    assert(cursor >= 0 && cursor <= s.count);
    index := cursor;
    value: s64;

    while index < s.count && my_is_digit(s[index]) {
        digit := cast(s64) (s[index] - #char "0");
        if value > (0x7fffffffffffffff - digit) / 10 value = 0x7fffffffffffffff;
        else value = value * 10 + digit;
        index += 1;
    }

    return index, value;
}

// The text `format_string` makes with `args`, in a new string. See `print_to_builder` for the format. When
// the formatting fails the result is an empty string and an error has been logged. It is allocated
// with the context allocator and the caller frees it with `free`. Use `tprint` to avoid freeing.
//
// ```jai
// s := sprint("% is %", "x", 5);
// defer free(s);
// assert(s == "x is 5");
// ```
// Sources: [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:30:32], [@jblow-stream-2025-03-19-macrodata-refinement, 0:02:32], [@jblow-stream-2025-03-17-documentholio, 1:24:30]
sprint :: (format_string: string, args: ..Any) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    formatted := print_to_builder(*builder, format_string, ..args);

    assert(formatted, "sprint: out of memory");

    return builder_to_string(*builder);
} @UseResult @PrintLike @FormatsToString

print :: print_to_builder;

// Like `sprint`, but the string is in temporary storage. It must not be freed; it lasts until the temporary
// storage is reset.
//
// ```jai
// assert(tprint("%-%", 1, 2) == "1-2");
// reset_temporary_storage();
// ```
// Sources: [@jblow-stream-2019-01-29-compiler-programming-game-code-cleanup-no, 0:49:55], [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 2:08:33], [@jblow-2018-02-05-super-stream-sunday-launcher-box-2, 2:05:30]
tprint :: (format_string: string, args: ..Any) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    formatted := print_to_builder(*builder, format_string, ..args);

    assert(formatted, "tprint: out of memory");

    push_allocator(temp);

    return builder_to_string(*builder);
} @UseResult @PrintLike @FormatsToString

// Writes the byte `_c` to standard output.
//
// ```jai
// print_character(#char "!");
// print_character(#char "\n");
// ```
// Sources: [@corruptmemory/jai-wayland, examples/dump_keymap.jai:58], [@bit69tream/nbtex, parser.jai:48], [@sl3dge78/jaiboy, common/gb.jai:194]
print_character :: (_c: u8) {
    write_string(string.{ 1, *_c });
}
