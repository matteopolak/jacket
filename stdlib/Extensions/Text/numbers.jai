// Whole numbers from text and as text. Both are strict: no spaces, no separators, no overflow.

// The number `text` writes in `base` (2 to 36): an optional `+` or `-`, then at least one digit. Letters may be either
// case. Returns `0, false` for an empty text, a stray byte, or a value that does not fit in an `s64`.
//
// ```jai
// Text :: #import "Extensions/Text";
// value, ok := Text.parse_int("-42");
// assert(ok && value == -42);
// value, ok = Text.parse_int("ff", 16);
// assert(ok && value == 255);
// _, ok = Text.parse_int(" 1");
// assert(!ok);
// _, ok = Text.parse_int("9223372036854775808");
// assert(!ok);
// min, ok2 := Text.parse_int("-9223372036854775808");
// assert(ok2 && min == -9223372036854775807 - 1);
// ```
parse_int :: (text: string, base := 10) -> s64, bool {
    at := 0;
    negative := false;

    if text.count > 0 && (text[0] == #char "-" || text[0] == #char "+") {
        negative = text[0] == #char "-";
        at = 1;
    }

    magnitude, ok := parse_uint(slice(text, at, text.count), base);

    if !ok return 0, false;

    if negative {
        if magnitude > 0x8000000000000000 return 0, false;

        return cast,trunc(s64) (0 - magnitude), true;
    }

    if magnitude > 0x7FFFFFFFFFFFFFFF return 0, false;

    return cast(s64) magnitude, true;
}

// The unsigned number `text` writes in `base` (2 to 36): digits only, at least one. Returns `0, false` for an empty text,
// a stray byte (a sign included), or a value that does not fit in a `u64`.
//
// ```jai
// Text :: #import "Extensions/Text";
// value, ok := Text.parse_uint("18446744073709551615");
// assert(ok && value == 0xFFFFFFFFFFFFFFFF);
// _, ok = Text.parse_uint("18446744073709551616");
// assert(!ok);
// _, ok = Text.parse_uint("-1");
// assert(!ok);
// ```
parse_uint :: (text: string, base := 10) -> u64, bool {
    assert(base >= 2 && base <= 36, "Text.parse_uint: the base is 2 to 36");

    if text.count == 0 return 0, false;

    value: u64;
    limit := 0xFFFFFFFFFFFFFFFF / cast(u64) base;

    for byte: text {
        digit := digit_value(byte);

        if digit < 0 || digit >= base return 0, false;

        if value > limit return 0, false;

        value *= cast(u64) base;

        if value > 0xFFFFFFFFFFFFFFFF - cast(u64) digit return 0, false;

        value += cast(u64) digit;
    }

    return value, true;
}

// `value` written in `base` (2 to 36) with small letters for digits above 9 and a `-` for a negative number, as a new
// string the caller frees. `min_digits` pads with zeros.
//
// ```jai
// Text :: #import "Extensions/Text";
// text := Text.format_int(-255, 16);
// defer free(text);
// assert(text == "-ff");
// padded := Text.format_int(5, 2, 8);
// defer free(padded);
// assert(padded == "00000101");
// ```
format_int :: (value: s64, base := 10, min_digits := 1) -> string {
    if value < 0 return format_digits(0 - cast,trunc(u64) value, base, min_digits, true);

    return format_digits(cast(u64) value, base, min_digits, false);
}

// `value` written in `base` (2 to 36), as `format_int` does.
//
// ```jai
// Text :: #import "Extensions/Text";
// text := Text.format_uint(0xFFFFFFFFFFFFFFFF);
// defer free(text);
// assert(text == "18446744073709551615");
// ```
format_uint :: (value: u64, base := 10, min_digits := 1) -> string {
    return format_digits(value, base, min_digits, false);
}

// The value of the hexadecimal digit `c`, 0 to 15, for `0`-`9`, `a`-`f` and `A`-`F`; -1 for any other byte.
//
// ```jai
// Text :: #import "Extensions/Text";
// assert(Text.hex_digit(#char "7") == 7);
// assert(Text.hex_digit(#char "f") == 15 && Text.hex_digit(#char "F") == 15);
// assert(Text.hex_digit(#char "g") == -1);
// ```
hex_digit :: inline (c: u8) -> int {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;
    if c >= #char "A" && c <= #char "F" return c - #char "A" + 10;

    return -1;
}

#scope_module

digit_value :: (c: u8) -> int {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "a" && c <= #char "z" return c - #char "a" + 10;
    if c >= #char "A" && c <= #char "Z" return c - #char "A" + 10;

    return -1;
}

format_digits :: (value: u64, base: int, min_digits: int, negative: bool) -> string {
    assert(base >= 2 && base <= 36, "Text.format_int: the base is 2 to 36");

    letters := "0123456789abcdefghijklmnopqrstuvwxyz";
    buffer: [64] u8; // a `u64` has at most 64 digits; the padding goes straight into the result
    at := buffer.count;
    rest := value;

    while rest > 0 {
        at -= 1;
        buffer[at] = letters[cast(int) (rest % cast(u64) base)];
        rest /= cast(u64) base;
    }

    digits := buffer.count - at;
    zeros := max(min_digits - digits, 0);
    sign := ifx negative then 1 else 0;
    result := alloc_string(sign + zeros + digits);

    if negative result.data[0] = #char "-";

    memset(result.data + sign, #char "0", zeros);
    memcpy(result.data + sign + zeros, buffer.data + at, digits);

    return result;
}
