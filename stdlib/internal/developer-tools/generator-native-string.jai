#scope_module
#import "Basic";

GM_String_Extent :: struct {
    found: bool;
    ambiguous: bool;
    units: int;
    width: int;
}

gm_string_source_type :: (native: CXType) -> bool {
    return native.kind == .ConstantArray || native.kind == .IncompleteArray || native.kind == .Pointer || native.kind == .ObjCObjectPointer;
}

gm_native_string_extent :: (cur: CXCursor, depth := 0) -> GM_String_Extent {
    result: GM_String_Extent;

    if depth > 128 {
        result.found = true;
        result.ambiguous = true;
        return result;
    }

    if cur.kind == .StringLiteral {
        type := clang_getCanonicalType(clang_getCursorType(cur));
        count := clang_getArraySize(type);
        width := clang_Type_getSizeOf(clang_getArrayElementType(type));

        result.found = true;
        result.ambiguous = count < 1 || width < 1;
        if !result.ambiguous {
            result.units = count - 1;
            result.width = width;
        }

        return result;
    }

    children := native_children(cur);

    defer array_free(children);

    for child: children {
        if clang_isExpression(child.kind) == 0 continue;

        nested := gm_native_string_extent(child, depth + 1);
        if !nested.found continue;
        if !result.found result = nested;
        else if nested.ambiguous || nested.units != result.units || nested.width != result.width result.ambiguous = true;
    }

    return result;
}

// The characters of the string literal `cur` without the zero at its end, and whether they could be read. libclang gives a
// string's bytes only up to its first zero, so they are read from the literal as Clang writes it: a prefix, and escapes for
// what is not printable.
gm_string_units :: (cur: CXCursor) -> [..] s64, bool {
    units: [..] s64;
    extent := gm_native_string_extent(cur);

    if !extent.found || extent.ambiguous return units, false;

    spelled := clang_getCursorSpelling(cur);

    defer clang_disposeString(spelled);
    text := to_string(clang_getCString(spelled));

    while text && text[0] != #char "\"" advance(*text);

    if text.count < 2 || text[text.count - 1] != #char "\"" return units, false;

    advance(*text);
    text.count -= 1;

    while text {
        // Clang ends the literal and starts it again where a digit would join the escape before it.
        if text[0] == #char "\"" {
            if text.count < 2 || text[1] != #char "\"" return units, false;
            advance(*text, 2);
            continue;
        }

        unit, valid := gm_take_character(*text);
        if !valid return units, false;

        if unit > 0xffff && extent.width == 2 {
            array_add(*units, 0xd800 + ((unit - 0x10000) >> 10));
            array_add(*units, 0xdc00 + ((unit - 0x10000) & 0x3ff));
        } else array_add(*units, unit);
    }

    // A shorter array takes the string without its zero, and a longer one fills up with zeros.
    return units, units.count <= extent.units + 1;
}

#scope_file

// Takes one character or escape from the start of `text`.
gm_take_character :: (text: *string) -> s64, bool {
    first := text.*[0];

    advance(text);
    if first != #char "\\" return first, true;
    if !text.count return 0, false;

    kind := text.*[0];

    if kind >= #char "0" && kind <= #char "7" return gm_take_digits(text, 8, 3), true;

    advance(text);

    if kind == {
        case #char "a"; return 7, true;
        case #char "b"; return 8, true;
        case #char "t"; return 9, true;
        case #char "n"; return 10, true;
        case #char "v"; return 11, true;
        case #char "f"; return 12, true;
        case #char "r"; return 13, true;
        case #char "x"; return gm_take_digits(text, 16, 8), true;
        case #char "u"; return gm_take_digits(text, 16, 4), true;
        case #char "U"; return gm_take_digits(text, 16, 8), true;
        case #char "\\"; return kind, true;
        case #char "\""; return kind, true;
        case #char "'"; return kind, true;
        case #char "?"; return kind, true;
    }

    return 0, false;
}

gm_take_digits :: (text: *string, base: s64, most: int) -> s64 {
    value: s64;

    for 1..most {
        if !text.count break;

        digit := gm_digit(text.*[0]);
        if digit < 0 || digit >= base break;

        value = value * base + digit;
        advance(text);
    }

    return value;
}

gm_digit :: (character: u8) -> s64 {
    if character >= #char "0" && character <= #char "9" return character - #char "0";
    if character >= #char "a" && character <= #char "f" return character - #char "a" + 10;
    if character >= #char "A" && character <= #char "F" return character - #char "A" + 10;

    return -1;
}
