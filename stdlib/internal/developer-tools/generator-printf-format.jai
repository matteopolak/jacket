#scope_module
// Finds the functions that take a printf format and its arguments, so that `generate_printf_wrappers` writes a
// wrapper that takes a Jai format string instead.

// Whether `cur`, a variadic function whose type is `type`, has a printf format attribute naming its last fixed
// argument as the format, as `void Text(const char *fmt, ...) __attribute__((format(printf, 1, 2)))`. A `va_list`
// form (`format(printf, 1, 0)`) and other formats, such as scanf, do not count. The attribute's argument indices
// count a C++ method's implicit `this`, which `type.arguments` holds first.
gm_takes_printf_format :: (cur: CXCursor, type: *Function_Type) -> bool {
    if !type || !(type.flags & .VARIADIC) || type.arguments.count == 0 || clang_Cursor_hasAttrs(cur) == 0 return false;

    printed := clang_getCursorPrettyPrinted(cur, null);

    defer clang_disposeString(printed);
    text := to_string(clang_getCString(printed));

    for spelling: string.["format(", "__format__("] {
        rest := text;

        while true {
            found, _, after := split_from_left(rest, spelling);
            if !found break;

            rest = after;
            archetype, format_index, first_index, ok := gm_format_attribute_arguments(after);

            if ok && (archetype == "printf" || archetype == "gnu_printf") && format_index == type.arguments.count && first_index == format_index + 1 return true;
        }
    }

    return false;
}

#scope_file

#import "Basic";
#import "String";

// The three arguments of a format attribute, from the text after its `(`: `printf, 1, 2)`.
gm_format_attribute_arguments :: (text: string) -> archetype: string, format_index: int, first_index: int, ok: bool {
    found, inside := split_from_left(text, ")");
    if !found return "", 0, 0, false;

    parts := split(inside, ",");

    defer array_free(parts);
    if parts.count != 3 return "", 0, 0, false;

    archetype := trim(parts[0]);
    while begins_with(archetype, "__") && ends_with(archetype, "__") && archetype.count > 4 archetype = slice(archetype, 2, archetype.count - 4);

    format_index, format_ok := string_to_int(trim(parts[1]));
    first_index, first_ok := string_to_int(trim(parts[2]));

    return archetype, format_index, first_index, format_ok && first_ok;
}
