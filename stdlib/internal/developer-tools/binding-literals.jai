#scope_module

// Returns whether `c` is `0` to `9`, `a` to `f` or `A` to `F`.
is_hex_digit :: (c: u32) -> bool {
    return (c >= #char "0" && c <= #char "9") || (c >= #char "a" && c <= #char "f") || (c >= #char "A" && c <= #char "F");
}

// Returns whether `suffix` is a valid C integer suffix.
//
// Accepts an optional leading `u` or `U` followed by nothing, `z`, `Z`, `l`, `L`, `ll` or `LL`.
is_valid_int_literal_suffix :: (suffix: string) -> bool {
    suffix := suffix;
    if suffix.count > 0 && (suffix[0] == #char "u" || suffix[0] == #char "U") suffix = slice(suffix, 1, suffix.count - 1);
    return suffix == "" || suffix == "z" || suffix == "Z" || suffix == "l" || suffix == "L" || suffix == "ll" || suffix == "LL";
}

// Returns whether `suffix` is empty, `f` or `F`.
is_valid_float_literal_suffix :: (suffix: string) -> bool {
    return suffix == "" || suffix == "f" || suffix == "F";
}

// Returns the Jai spelling of the C floating-point literal `c_value`, and whether it is one.
//
// A literal needs a digit and a `.` or an exponent. The suffix is dropped, a missing fraction is written as
// `.0` (`1.` becomes `1.0` and `1e5` becomes `1.0e5`). Gives an empty value and false for anything else. The
// value is in temporary storage or points into `c_value`.
convert_float_literal :: (c_value: string) -> value: string, success: bool {
    index: s64;
    while index < c_value.count && literal_digit(c_value[index]) index += 1;

    digits := index;
    dot := false;
    trailing_dot := false;

    if index < c_value.count && c_value[index] == #char "." {
        dot = true;
        index += 1;
        start := index;

        while index < c_value.count && literal_digit(c_value[index]) index += 1;

        trailing_dot = index == start;
        digits += index - start;
    }

    if digits == 0 return "", false;

    exponent_start := index;
    exponent := false;

    if index < c_value.count && (c_value[index] == #char "e" || c_value[index] == #char "E") {
        exponent = true;
        index += 1;
        if index < c_value.count && (c_value[index] == #char "+" || c_value[index] == #char "-") index += 1;

        start := index;

        while index < c_value.count && literal_digit(c_value[index]) index += 1;
        if index == start return "", false;
    }

    if (!dot && !exponent) || !is_valid_float_literal_suffix(slice(c_value, index, c_value.count - index)) return "", false;

    mantissa := slice(c_value, 0, exponent_start);
    if !dot return tprint("%.0%", mantissa, slice(c_value, exponent_start, index - exponent_start)), true;
    if trailing_dot return tprint("%0%", mantissa, slice(c_value, exponent_start, index - exponent_start)), true;

    return slice(c_value, 0, index), true;
}

// Returns the shortest spelling of `value` that reads back as a Jai float: a fraction is always present, so
// an exponent never follows a bare integer.
//
// ```
// jai_float_text(5e-324)   // "5.0e-324"
// ```
jai_float_text :: (value: float64) -> string {
    text := tprint("%", FormatFloat.{ value = value, mode = .SHORTEST });
    if contains(text, ".") return text;

    exponent := find_index_from_left(text, #char "e");
    if exponent < 0 exponent = find_index_from_left(text, #char "E");
    if exponent < 0 return tprint("%.0", text);

    return tprint("%.0%", slice(text, 0, exponent), slice(text, exponent, text.count - exponent));
}

// Returns the C string literal `c_literal`, quotes included, with the escapes Jai spells differently:
// octal `\177` and the escapes `\a \b \f \v \? \'` become `\x7f`, `\x07`, `\x08`, `\x0c`, `\x0b`, `?` and `'`.
//
// ```
// jai_string_escapes("\"\\177DOF\"")   // "\x7fDOF"
// ```
jai_string_escapes :: (c_literal: string) -> string {
    builder: String_Builder;

    index := 0;

    while index < c_literal.count {
        c := c_literal[index];

        index += 1;

        if c != #char "\\" || index >= c_literal.count {
            append(*builder, string.{ 1, *c });
            continue;
        }

        escape := c_literal[index];

        index += 1;

        if escape >= #char "0" && escape <= #char "7" {
            value: u32 = escape - #char "0";
            digits := 1;

            while digits < 3 && index < c_literal.count && c_literal[index] >= #char "0" && c_literal[index] <= #char "7" {
                value = value * 8 + (c_literal[index] - #char "0");
                index += 1;
                digits += 1;
            }

            if escape == #char "0" && digits == 1 append(*builder, "\\0");
            else print_to_builder(*builder, "\\x%", formatInt(value & 255, base = 16, minimum_digits = 2));
        } else if escape == #char "a" append(*builder, "\\x07");
        else if escape == #char "b" append(*builder, "\\x08");
        else if escape == #char "f" append(*builder, "\\x0c");
        else if escape == #char "v" append(*builder, "\\x0b");
        else if escape == #char "?" append(*builder, "?");
        else if escape == #char "'" append(*builder, "'");
        else {
            append(*builder, "\\");
            append(*builder, string.{ 1, *escape });
        }
    }

    return builder_to_string(*builder);
}

// Returns the Jai spelling of the C literal `c_value`, whether it converted, and whether it is a string.
//
// A string must be one properly closed string; its escapes are written as [jai_string_escapes] does. Hexadecimal integers keep their
// digits with a `0x` prefix, octal integers are written in hexadecimal, `0b` integers stay binary and decimal
// integers keep their digits; integer suffixes are dropped. Anything with a `.` or an exponent goes through
// [convert_float_literal]. Gives an empty value and false for text that is not a well-formed literal, and for
// an octal or binary value above 64 bits. The value is in temporary storage or points into `c_value`.
convert_literal_value :: (c_value: string) -> value: string, success: bool, was_string := false {
    if !c_value return "", false, false;

    if c_value[0] == #char "\"" {
        if c_value.count < 2 || c_value[c_value.count - 1] != #char "\"" return "", false, false;

        index: s64 = 1;
        last := c_value.count - 1;

        while index < last {
            if c_value[index] == #char "\\" index += 2;
            else if c_value[index] == #char "\"" return "", false, false;
            else index += 1;
        }

        // A backslash before the closing quote would escape it.
        if index != last return "", false, false;

        return jai_string_escapes(c_value), true, true;
    }

    if c_value.count >= 2 && c_value[0] == #char "0" && (c_value[1] == #char "x" || c_value[1] == #char "X") {
        index: s64 = 2;
        while index < c_value.count && is_hex_digit(c_value[index]) index += 1;
        if index == 2 || !is_valid_int_literal_suffix(slice(c_value, index, c_value.count - index)) return "", false, false;
        return tprint("0x%", slice(c_value, 2, index - 2)), true, false;
    }

    for c: c_value if c == #char "." || c == #char "e" || c == #char "E" {
        text, ok := convert_float_literal(c_value);
        return text, ok, false;
    }

    if c_value[0] == #char "0" {
        index: s64 = 1;
        base: u64 = 8;
        binary := c_value.count >= 2 && (c_value[1] == #char "b" || c_value[1] == #char "B");

        if binary {
            index = 2;
            base = 2;
        }

        start := index;
        number: u64;

        while index < c_value.count && literal_digit(c_value[index]) {
            digit := cast(u64) (c_value[index] - #char "0");
            if digit >= base || number > (0xffffffffffffffff - digit) / base return "", false, false;
            number = number * base + digit;
            index += 1;
        }

        if (binary && index == start) || !is_valid_int_literal_suffix(slice(c_value, index, c_value.count - index)) return "", false, false;
        if binary return tprint("0b%", slice(c_value, start, index - start)), true, false;

        return tprint("0x%", formatInt(number, base = 16)), true, false;
    }

    index: s64;
    while index < c_value.count && literal_digit(c_value[index]) index += 1;
    if index == 0 || !is_valid_int_literal_suffix(slice(c_value, index, c_value.count - index)) return "", false, false;

    return slice(c_value, 0, index), true, false;
}

emit_model_quoted :: (builder: *String_Builder, text: string) {
    append(builder, "\"");

    for c: text {
        if c == #char "\n" append(builder, "\\n");
        else if c == #char "\r" append(builder, "\\r");
        else if c < 32 || c > #char "~" {
            digits := "0123456789abcdef";
            append(builder, "\\x");
            append(builder, string.{ 1, digits.data + (c >> 4) });
            append(builder, string.{ 1, digits.data + (c & 15) });
        } else {
            if c == #char "\\" || c == #char "\"" append(builder, "\\");
            append(builder, string.{ 1, *c });
        }
    }

    append(builder, "\"");
}

#scope_file
#import "Basic";
#import "String";

literal_digit :: (c: u8) -> bool {
    return c >= #char "0" && c <= #char "9";
}
