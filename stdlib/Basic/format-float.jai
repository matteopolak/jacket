// Appends the float in `format` to `builder`, as `print` does with a [FormatFloat].
//
// ```jai
// builder: String_Builder;
// defer free_buffers(*builder);
// print_float(*builder, formatFloat(3.14159, trailing_width = 2));
// assert(builder_to_string(*builder,, temp) == "3.14");
// ```
// Sources: [@sjorsdonkers/toml-jai, src/serialize.jai:241], [@drshapeless/json-parser, module.jai:283]
print_float :: (builder: *String_Builder, format: FormatFloat) {
    emit_float(builder, format);
}

// [print_float], returning the number of bytes it appended.
// Sources: [@electro593/jai-json, modules/JSON.jai:239], [@electro593/just-an-idea, server/src/modules/Json.jai:239]
stb_print_float :: (builder: *String_Builder, format: FormatFloat) -> int {
    before := builder_string_length(builder);
    emit_float(builder, format);
    return builder_string_length(builder) - before;
}

#scope_file
emit_float :: (builder: *String_Builder, format: FormatFloat) {
    item := format.value;
    if !item.type || !item.value_pointer {
        append(builder, "(null Any)");
        return;
    }

    item.type = formatter_base_type(item.type);
    assert(item.type.type == .FLOAT, "FormatFloat requires a float value");

    if item.type.runtime_size == 16 {
        emit_wide_float(builder, format, item);
        return;
    }

    if item.type.runtime_size == 2 {
        emit_half(builder, format, item);
        return;
    }

    bits := get_u64_from_void_pointer(item.value_pointer, item.type.runtime_size);
    wide := item.type.runtime_size == 8;
    negative := ifx wide then (bits >> 63) != 0 else (bits >> 31) != 0;
    exponent := ifx wide then (bits >> 52) & 0x7ff else (bits >> 23) & 0xff;
    fraction := ifx wide then bits & 0x000fffffffffffff else bits & 0x7fffff;
    prefix: u8;

    if negative prefix = 45;
    else if format.positive_number_prefix == .PLUS prefix = 43;
    else if format.positive_number_prefix == .SPACE prefix = 32;

    if exponent == (ifx wide then cast(u64) 0x7ff else 0xff) {
        emit_special(builder, format, prefix, fraction != 0);
        return;
    }

    value: float64;
    if wide value = (cast(*float64) item.value_pointer).*;
    else value = cast(float64) (cast(*float32) item.value_pointer).*;
    if negative value = -value;

    precision := format.trailing_width;
    if precision < 0 precision = 6;

    conversion: u8 = 102;
    if format.mode == .SCIENTIFIC conversion = 101;
    else if format.mode == .SHORTEST conversion = 103;

    raw: string;
    text: string;
    storage: [FLOAT_TEXT_STORAGE] u8;
    integer_limit: float64 = 9007199254740992.0;

    power_of_two := fraction == 0 && exponent > 1;

    if format.mode == .SHORTEST {
        raw = shortest_text(value, wide, power_of_two);
    } else if format.mode == .DECIMAL && format.trailing_width < 0 && value >= integer_limit {
        raw = padded_integer(value);
    } else {
        fast: bool;
        text, fast = fast_float_text(value, conversion, precision, *storage);
        if !fast raw = portable_float(value, conversion, precision);
    }

    defer free(raw);
    if raw.data text = raw;

    lay_out_float(builder, format, text, prefix);
}

// `NaN` or `Inf` after `prefix`, right-aligned to `format.width`.
emit_special :: (builder: *String_Builder, format: FormatFloat, prefix: u8, nan: bool) {
    text := ifx nan then "NaN" else "Inf";
    count := text.count;

    if prefix != 0 count += 1;

    formatter_repeat(builder, 32, max(cast(s64) 0, format.width - count));
    if prefix != 0 append(builder, prefix);

    append(builder, text);
}

// A 16-byte float, `float128` or an x87 `long double`, from the exact decimal digits of its
// significand; the shortest form of a `float128` is the fewest digits that read back as it.
emit_wide_float :: (builder: *String_Builder, format: FormatFloat, item: Any) {
    words := cast(*u64) item.value_pointer;
    low := words[LOW_WORD_OF_16];
    high := words[1 - LOW_WORD_OF_16];
    x87 := item.type != type_info(float128);
    negative: bool;
    biased: s64;
    mantissa_high: u64;
    nan: bool;

    if x87 {
        negative = (high & 0x8000) != 0;
        biased = cast(s64) (high & 0x7fff);
        nan = (low << 1) != 0;
    } else {
        negative = (high >> 63) != 0;
        biased = cast(s64) ((high >> 48) & 0x7fff);
        mantissa_high = high & 0xffff_ffff_ffff;
        nan = mantissa_high != 0 || low != 0;
        if biased != 0 mantissa_high |= 0x1_0000_0000_0000;
    }

    prefix: u8;

    if negative prefix = 45;
    else if format.positive_number_prefix == .PLUS prefix = 43;
    else if format.positive_number_prefix == .SPACE prefix = 32;

    if biased == 0x7fff {
        emit_special(builder, format, prefix, nan);
        return;
    }

    scale := (ifx biased == 0 then 1 else biased) - 16383 - (ifx x87 then 63 else 112);
    precision := format.trailing_width;

    if precision < 0 precision = 6;

    raw: string;

    if format.mode == .SHORTEST {
        // At most 21 digits for the x87's 64-bit significand, 36 for binary128's 113 bits.
        if x87 {
            power_of_two := low == 0x8000_0000_0000_0000 && biased > 1;
            raw = shortest_binary_text(0, low, scale, power_of_two, 21);
        } else {
            power_of_two := mantissa_high == 0x1_0000_0000_0000 && low == 0 && biased > 1;
            raw = shortest_binary_text(mantissa_high, low, scale, power_of_two, 36);
        }
    } else {
        conversion: u8 = ifx format.mode == .SCIENTIFIC then cast(u8) #char "e" else #char "f";
        raw = portable_decimal(mantissa_high, low, scale, conversion, precision);
    }

    defer free(raw);
    lay_out_float(builder, format, raw, prefix);
}

// A `float16`, from the exact decimal digits of its significand like a 16-byte float.
emit_half :: (builder: *String_Builder, format: FormatFloat, item: Any) {
    bits := (cast(*u16) item.value_pointer).*;
    biased := cast(s64) ((bits >> 10) & 0x1f);
    mantissa := cast(u64) (bits & 0x3ff);
    prefix: u8;

    if (bits & 0x8000) != 0 prefix = 45;
    else if format.positive_number_prefix == .PLUS prefix = 43;
    else if format.positive_number_prefix == .SPACE prefix = 32;

    if biased == 0x1f {
        emit_special(builder, format, prefix, mantissa != 0);
        return;
    }

    if biased != 0 mantissa |= 0x400;

    scale := (ifx biased == 0 then 1 else biased) - 15 - 10;
    raw: string;

    if format.mode == .SHORTEST {
        raw = shortest_binary_text(0, mantissa, scale, mantissa == 0x400 && biased > 1, 5);
    } else {
        precision := format.trailing_width;
        if precision < 0 precision = 6;

        conversion: u8 = ifx format.mode == .SCIENTIFIC then cast(u8) #char "e" else #char "f";
        raw = portable_decimal(0, mantissa, scale, conversion, precision);
    }

    defer free(raw);
    lay_out_float(builder, format, raw, prefix);
}

// The `g` text with the fewest significant digits (at most `limit`, which must suffice for the
// format) that reads back as the binary float mantissa * 2^scale. A decimal reads back when it
// lies between the midpoints to the neighbouring floats (on them too for an even mantissa, which
// wins ties). Below a `power_of_two` the lower neighbour is half as far.
shortest_binary_text :: (mantissa_high: u64, mantissa_low: u64, scale: s64, power_of_two: bool, limit: s64) -> string {
    // The midpoints, in units of 2^(scale - 2): 4 * mantissa - 2 and + 2, but - 1 below a power
    // of two, whose lower neighbour is half as far.
    mantissa := nat_from(mantissa_high);

    nat_shift(*mantissa, 32);
    nat_add(*mantissa, cast(u32) (mantissa_low >> 32));
    nat_shift(*mantissa, 32);
    nat_add(*mantissa, cast,trunc(u32) mantissa_low);
    nat_shift(*mantissa, 2);
    defer array_free(mantissa.words);

    below := nat_copy(mantissa);

    defer array_free(below.words);
    gap := nat_from(ifx power_of_two then cast(u64) 1 else 2);

    defer array_free(gap.words);
    nat_subtract(*below, gap);

    above := nat_copy(mantissa);

    defer array_free(above.words);
    nat_add(*above, 2);

    inclusive := (mantissa_low & 1) == 0;
    low := 1;
    high := limit;

    // A digit count that reads back keeps doing so with more digits: bisect.
    while low < high {
        middle := (low + high) / 2;
        text := portable_decimal(mantissa_high, mantissa_low, scale, #char "e", middle - 1);
        digits, decimal_scale := scientific_digits(text);
        lower := compare_scaled(digits, decimal_scale, below, scale - 2);
        upper := compare_scaled(digits, decimal_scale, above, scale - 2);

        free(text);
        array_free(digits.words);

        inside := ifx inclusive then lower >= 0 && upper <= 0 else lower > 0 && upper < 0;
        if inside high = middle;
        else low = middle + 1;
    }

    return portable_decimal(mantissa_high, mantissa_low, scale, #char "g", low);
}

// The digits of an `e` text from [portable_decimal] as an integer, and the power of ten it is
// scaled by.
scientific_digits :: (text: string) -> Natural, s64 {
    digits: Natural;
    after_point: s64;
    point := false;
    cursor: s64;

    while cursor < text.count && text[cursor] != #char "e" {
        byte := text[cursor];

        if byte == #char "." {
            point = true;
        } else {
            nat_multiply(*digits, 10);
            nat_add(*digits, cast(u32) byte - #char "0");
            if point after_point += 1;
        }

        cursor += 1;
    }

    cursor += 1;
    negative := cursor < text.count && text[cursor] == #char "-";

    if cursor < text.count && (text[cursor] == #char "-" || text[cursor] == #char "+") cursor += 1;

    exponent: s64;

    while cursor < text.count {
        exponent = exponent * 10 + cast(s64) text[cursor] - #char "0";
        cursor += 1;
    }

    if negative exponent = -exponent;

    return digits, exponent - after_point;
}

// The order of digits * 10^decimal_scale against bound * 2^binary_scale: -1, 0 or 1.
compare_scaled :: (digits: Natural, decimal_scale: s64, bound: Natural, binary_scale: s64) -> s64 {
    left := nat_copy(digits);
    right := nat_copy(bound);

    defer array_free(left.words);
    defer array_free(right.words);

    // 10^n is 5^n * 2^n.
    if decimal_scale >= 0 nat_multiply_five_power(*left, decimal_scale);
    else nat_multiply_five_power(*right, -decimal_scale);

    twos := decimal_scale - binary_scale;
    if twos >= 0 nat_shift(*left, twos);
    else nat_shift(*right, -twos);

    return nat_compare(left, right);
}

// Appends `text`, the digits of a finite float, after `prefix`, with `format`'s width, separators,
// zero removal and exponent character.
lay_out_float :: (builder: *String_Builder, format: FormatFloat, text: string, prefix: u8) {
    point: s64 = -1;
    exponent_at := text.count;

    for byte, index: text {
        if byte == #char "." point = index;

        if byte == #char "e" || byte == #char "E" {
            exponent_at = index;
            break;
        }
    }

    fraction_end := exponent_at;
    removed: s64;
    zero_mode := format.zero_removal;

    if format.mode == .SHORTEST zero_mode = .YES;

    if point >= 0 && zero_mode != .NO {
        minimum := point + 1;
        if zero_mode == .ONE_ZERO_AFTER_DECIMAL minimum += 1;
        while fraction_end > minimum && text[fraction_end - 1] == #char "0" fraction_end -= 1;
        if fraction_end == point + 1 fraction_end = point;

        removed = exponent_at - fraction_end;
    }

    trailing_spaces := ifx format.trailing_width >= 0 && format.mode != .SHORTEST then removed else 0;
    integer_end := ifx point >= 0 then point else exponent_at;
    separators: s64;

    if format.thousand_separators && integer_end > 0 separators = (integer_end - 1) / 3;

    count := fraction_end + (text.count - exponent_at) + separators + trailing_spaces;
    if prefix != 0 count += 1;

    formatter_repeat(builder, 32, max(cast(s64) 0, format.width - count));
    if prefix != 0 append(builder, prefix);

    // The text is ours (a stack buffer or an allocation), so the separators are patched in place.
    if point >= 0 && point < fraction_end text[point] = format.decimal_separator_character;

    if format.thousand_separators {
        for i: 0..fraction_end - 1 {
            if i > 0 && i < integer_end && (integer_end - i) % 3 == 0 append(builder, format.thousand_separator_character);
            append(builder, text[i]);
        }
    } else append(builder, text.data, fraction_end);

    if exponent_at < text.count {
        text[exponent_at] = format.exponent_character;
        append(builder, text.data + exponent_at, text.count - exponent_at);
    }

    formatter_repeat(builder, 32, trailing_spaces);
}

// The fewest significant digits that read back as `value`, as printed by the `g` conversion.
//
// It checks each try against the rounding interval with integer arithmetic and never calls the parser, so a program
// that prints does not compile the parsing code. Keep it that way.
shortest_text :: (value: float64, wide: bool, power_of_two: bool) -> string {
    limit := ifx wide then 17 else 9;
    low := 1;
    high := limit;
    matched_digits := 0;
    matched_up := false;

    // A digit count that round-trips keeps doing so with more digits, so the smallest one is
    // found by bisection instead of trying every count from one.
    while low < high {
        middle := (low + high) / 2;
        matches, rounded_up := reads_back(value, middle, wide, power_of_two);

        if matches {
            matched_digits = middle;
            matched_up = rounded_up;
            high = middle;
        } else low = middle + 1;
    }

    if matched_digits != low {
        matches, rounded_up := reads_back(value, low, wide, power_of_two);
        matched_digits = ifx matches then low else 0;
        matched_up = rounded_up;
    }

    assert(matched_digits > 0, "shortest float conversion failed to round-trip");
    storage: [FLOAT_TEXT_STORAGE] u8;
    text, owned := candidate_text(value, matched_digits, matched_up, *storage);

    if owned return text;

    return copy_string(text);
}

// A value too large to hold fractional digits keeps its first 18 significant digits and the rest
// are zeros, so the digits past that precision are not the exact integer the bits encode.
padded_integer :: (value: float64) -> string {
    scientific := float_text(value, 101, 17);

    defer free(scientific);

    digits: [32] u8;
    count: s64;
    exponent_value: s64;
    seen_exponent := false;

    // The value is at least 2^53, so its exponent is positive.
    for byte: scientific {
        if byte == #char "e" || byte == #char "E" {
            seen_exponent = true;
        } else if byte >= #char "0" && byte <= #char "9" {
            if seen_exponent {
                exponent_value = exponent_value * 10 + cast(s64) (byte - 48);
            } else {
                digits[count] = byte;
                count += 1;
            }
        }
    }

    builder: String_Builder;

    defer free_buffers(*builder);

    // A value below 10^17 has fewer digits than were asked for: the rest are the zeros of its fraction.
    append(*builder, .{ min(count, exponent_value + 1), digits.data });
    formatter_repeat(*builder, 48, max(cast(s64) 0, exponent_value + 1 - count));
    // The fraction a smaller value prints, for `zero_removal` to keep or remove.
    append(*builder, ".000000");

    return builder_to_string(*builder);
}

// Whether the text of `value` with `digits` significant digits reads back as `value`, and whether
// that text was rounded up. Normal powers of two have a smaller interval below than above: the
// nearest decimal can miss below while its ceiling still fits.
reads_back :: (value: float64, digits: s64, wide: bool, power_of_two: bool) -> matches: bool, rounded_up: bool {
    if candidate_reads_back(value, digits, wide, false, power_of_two) return true, false;
    if power_of_two && candidate_reads_back(value, digits, wide, true, power_of_two) return true, true;
    return false, false;
}

candidate_reads_back :: (value: float64, digits: s64, wide: bool, round_up: bool, power_of_two: bool) -> bool {
    matches, known := digits_read_back(value, wide, digits, round_up, power_of_two);
    if known return matches;

    storage: [FLOAT_TEXT_STORAGE] u8;
    text, owned := candidate_text(value, digits, round_up, *storage);

    defer if owned free(text);

    return text_reads_back(text, value, wide, power_of_two);
}

// The `g` text with `digits` significant digits: in `storage`, or allocated (`owned`) when it
// needs the big-integer path.
candidate_text :: (value: float64, digits: s64, round_up: bool, storage: *[FLOAT_TEXT_STORAGE] u8) -> text: string, owned: bool {
    text, fast := fast_float_text(value, 103, digits, storage, round_up);
    if fast return text, false;
    return portable_float(value, 103, digits, round_up), true;
}

// What `portable_float` returns, in a new allocation, without its big integers when possible.
float_text :: (value: float64, conversion: u8, precision: s64) -> string {
    storage: [FLOAT_TEXT_STORAGE] u8;
    text, fast := fast_float_text(value, conversion, precision, *storage);
    if fast return copy_string(text);
    return portable_float(value, conversion, precision);
}
