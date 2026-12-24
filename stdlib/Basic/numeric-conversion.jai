// Exact integer arithmetic is shared by decimal rendering and binary rounding.
#scope_module
portable_float :: (value: float64, conversion: u8, precision: s64) -> string {
    bits := (cast(*u64) *value).*;
    exponent := cast(s64) ((bits >> 52) & 0x7ff);
    mantissa := bits & 0x000fffffffffffff;

    if exponent != 0 mantissa |= 0x0010000000000000;

    binary_scale := ifx exponent == 0 then -1074 else exponent - 1023 - 52;

    return portable_decimal(0, mantissa, binary_scale, conversion, precision);
}

// The `f`, `e` or `g` text of the magnitude (high:low) * 2^binary_scale, from its exact decimal
// digits: what [portable_float] does for a float64, for any binary format up to 128 bits.
portable_decimal :: (mantissa_high: u64, mantissa_low: u64, binary_scale: s64, conversion: u8, precision: s64) -> string {
    high := mantissa_high;
    mantissa := mantissa_low;

    // The value is mantissa * 2^binary_scale; factors of two in the mantissa move into the scale,
    // which leaves fewer powers of five to multiply in below (2.5 needs one, not fifty-one).
    while (high != 0 || mantissa != 0) && binary_scale < 0 && (mantissa & 1) == 0 {
        mantissa = (mantissa >> 1) | (high << 63);
        high >>= 1;
        binary_scale += 1;
    }

    number := nat_from(high);

    nat_shift(*number, 32);
    nat_add(*number, cast(u32) (mantissa >> 32));
    nat_shift(*number, 32);
    nat_add(*number, cast,trunc(u32) mantissa);

    defer array_free(number.words);
    decimal_scale: s64;

    if binary_scale < 0 {
        decimal_scale = -binary_scale;
        nat_multiply_five_power(*number, decimal_scale);
    } else nat_shift(*number, binary_scale);

    exact := nat_decimal(*number);

    defer free(exact);
    assert(precision >= 0 && precision < 0x7fffffffffffffff - exact.count - 4, "float output length exceeds addressable storage");
    p := precision;

    if conversion == #char "f" {
        rounded := round_decimal(exact, exact.count - decimal_scale + p);
        defer free(rounded);
        return decimal_layout(rounded, p);
    }

    significant := ifx conversion == #char "g" then max(p, cast(s64) 1) else p + 1;
    rounded := round_decimal(exact, significant);

    defer free(rounded);
    decimal_exponent := ifx high == 0 && mantissa == 0 then 0 else exact.count - decimal_scale - 1;

    if rounded.count > significant {
        decimal_exponent += 1;
        rounded.count -= 1;
    }

    if conversion == #char "g" {
        result: string;
        if decimal_exponent < -4 || decimal_exponent >= significant result = scientific_layout(rounded, decimal_exponent);
        else result = decimal_layout(rounded, significant - decimal_exponent - 1);
        return trim_fraction(result);
    }

    return scientific_layout(rounded, decimal_exponent);
}

// Reads the digits of a number in `base`, with at most one point, from `cursor` into `number`. The digits past
// `significant_limit` significant ones are dropped, and stand as one digit of 1 when any of them is not zero.
parse_significand :: (text: string, cursor: *s64, base: u32, significant_limit: s64, number: *Natural) -> (digits: s64, significant: s64, scale: s64) {
    digits: s64;
    significant: s64;
    scale: s64;
    point := false;
    inexact := false;

    while cursor.* < text.count {
        byte := text[cursor.*];
        if byte == #char "." && !point {
            point = true;
            cursor.* += 1;
            continue;
        }

        digit := digit_value(byte);
        if digit >= base break;

        if significant < significant_limit {
            nat_multiply(number, base);
            nat_add(number, digit);
            if significant > 0 || digit != 0 significant += 1;
            if point scale -= 1;
        } else {
            if digit != 0 inexact = true;
            if !point scale += 1;
        }

        digits += 1;
        cursor.* += 1;
    }

    if inexact {
        nat_multiply(number, base);
        nat_add(number, 1);
        significant += 1;
        scale -= 1;
    }

    return digits, significant, scale;
}

// The exponent after `marker` at `cursor`, saturated, or 0 and `cursor` unmoved when no digits follow it.
parse_exponent :: (text: string, cursor: *s64, marker: u8) -> s64 {
    if cursor.* >= text.count || to_lower(text[cursor.*]) != marker return 0;

    end := cursor.* + 1;
    minus := false;

    if end < text.count && (text[end] == #char "+" || text[end] == #char "-") {
        minus = text[end] == #char "-";
        end += 1;
    }

    start := end;
    exponent: s64;

    while end < text.count && is_digit(text[end]) {
        digit := cast(s64) (text[end] - #char "0");
        if exponent <= (0x7fffffffffffffff - digit) / 10 exponent = exponent * 10 + digit;
        else exponent = 0x7fffffffffffffff;
        end += 1;
    }

    if end == start return 0;

    cursor.* = end;

    return ifx minus then -exponent else exponent;
}

parse_float_number :: (text: string, $T := float64) -> (result: T, success: bool, remainder: string) {
    #assert T == float64 || T == float32 || T == float128;
    layout := float_layout(T);
    sign_mask := layout.sign;
    infinity := layout.infinity;
    quiet_nan := layout.quiet_nan;
    cursor: s64;

    while cursor < text.count && is_space(text[cursor]) cursor += 1;

    negative := false;

    if cursor < text.count && (text[cursor] == #char "+" || text[cursor] == #char "-") {
        negative = text[cursor] == #char "-";
        cursor += 1;
    }

    sign := ifx negative then sign_mask else .{};

    first := ifx cursor < text.count then to_lower(text[cursor]) else 0;

    if first == #char "i" && word_at(text, cursor, "inf") {
        cursor += 3;
        if word_at(text, cursor, "inity") cursor += 5;
        return float_bits(sign | infinity, T), true, advance(text, cursor);
    }

    if first == #char "n" && word_at(text, cursor, "nan") {
        cursor += 3;
        end := cursor;
        if end < text.count && text[end] == #char "(" {
            end += 1;
            while end < text.count && (is_alnum(text[end]) || text[end] == #char "_") end += 1;
            if end < text.count && text[end] == #char ")" cursor = end + 1;
        }

        return float_bits(sign | quiet_nan, T), true, advance(text, cursor);
    }

    base: u32 = 10;

    if cursor + 2 < text.count && text[cursor] == #char "0" && to_lower(text[cursor + 1]) == #char "x" {
        after := cursor + 2;
        if text[after] == #char "." after += 1;

        if after < text.count && digit_value(text[after]) < 16 {
            base = 16;
            cursor += 2;
        }
    }

    #if T != float128 if base == 10 {
        bits, status, rest := decimal_float_bits(text, cursor, T);
        if status == .DONE return float_bits(sign | Float_Bits.{ low = bits }, T), true, rest;
        if status == .NO_DIGITS return 0, false, text;
    }

    // A point halfway between two floats has at most this many significant digits, so later digits can
    // only say on which side of one the number lies: they count towards its size and, when not all
    // zero, as one more digit of 1. Without the limit a long text takes time quadratic in its length.
    significant_limit: s64;
    if base == 16 significant_limit = 32;
    else significant_limit = ifx T == float128 then 11600 else 800;

    number := nat_from(0);

    defer array_free(number.words);
    // The value is `number` times the base to the power `scale`, before the exponent.
    digits, significant, scale := parse_significand(text, *cursor, base, significant_limit, *number);

    if digits == 0 return 0, false, text;

    exponent := parse_exponent(text, *cursor, ifx base == 16 then cast(u8) 112 else 101);

    rest := advance(text, cursor);

    if significant == 0 return float_bits(sign, T), true, rest;

    denominator := nat_from(1);

    defer array_free(denominator.words);

    if base == 10 {
        // Compare decimal order before constructing a potentially enormous power.
        order := significant - 1 + scale;
        if exponent > layout.decimal_high - order return float_bits(sign | infinity, T), true, rest;
        if exponent < layout.decimal_low - order return float_bits(sign, T), true, rest;

        power := exponent + scale;
        if power >= 0 for i: 0..power - 1 nat_multiply(*number, 10);
        else for i: 0..(-power) - 1 nat_multiply(*denominator, 10);
    } else {
        order := nat_bit_count(number) - 1;
        if exponent > layout.bias + 1 - order - scale * 4 return float_bits(sign | infinity, T), true, rest;
        if exponent < -layout.bias - layout.mantissa_bits - 1 - order - scale * 4 return float_bits(sign, T), true, rest;

        power := exponent + scale * 4;
        if power >= 0 nat_shift(*number, power);
        else nat_shift(*denominator, -power);
    }

    return float_bits(sign | rational_bits(*number, *denominator, T), T), true, rest;
}

// Natural numbers in 32-bit words, also used by the binary-to-decimal fallbacks.
Natural :: struct {
    words: [..] u32;
}

nat_from :: (value: u64) -> Natural {
    result: Natural;

    if value != 0 {
        array_add(*result.words, cast,trunc(u32) value);
        if value >> 32 != 0 array_add(*result.words, cast(u32) (value >> 32));
    }

    return result;
}

nat_copy :: (value: Natural) -> Natural {
    result: Natural;
    for word: value.words array_add(*result.words, word);
    return result;
}

nat_trim :: (value: *Natural) {
    while value.words.count > 0 && value.words[value.words.count - 1] == 0 value.words.count -= 1;
}

nat_multiply :: (value: *Natural, factor: u32) {
    carry: u64;

    for *word: value.words {
        product := (cast(u64) word.*) * cast(u64) factor + carry;
        word.* = cast,trunc(u32) product;
        carry = product >> 32;
    }

    if carry != 0 array_add(*value.words, cast(u32) carry);
}

nat_multiply_five_power :: (value: *Natural, count: s64) {
    remaining := count;

    // 5^13 is the largest power of five that fits in a word.
    while remaining >= 13 {
        nat_multiply(value, 1220703125);
        remaining -= 13;
    }

    for i: 0..remaining - 1 nat_multiply(value, 5);
}

nat_add :: (value: *Natural, amount: u32) {
    carry := cast(u64) amount;

    for *word: value.words {
        sum := cast(u64) word.* + carry;
        word.* = cast,trunc(u32) sum;
        carry = sum >> 32;
        if carry == 0 return;
    }

    if carry != 0 array_add(*value.words, cast(u32) carry);
}

nat_shift :: (value: *Natural, bits: s64) {
    assert(bits >= 0);
    if value.words.count == 0 || bits == 0 return;

    whole := bits / 32;
    part := bits % 32;
    old := value.words.count;

    array_resize(*value.words, old + whole + 1);
    index := old;
    while index > 0 {
        index -= 1;
        value.words[index + whole] = value.words[index];
    }

    for i: 0..whole - 1 value.words[i] = 0;

    carry: u64;

    for i: whole..old + whole - 1 {
        word := ((cast(u64) value.words[i]) << part) | carry;
        value.words[i] = cast,trunc(u32) word;
        carry = word >> 32;
    }

    value.words[old + whole] = cast(u32) carry;
    nat_trim(value);
}

nat_compare :: (a: Natural, b: Natural) -> s64 {
    if a.words.count != b.words.count return ifx a.words.count < b.words.count then -1 else 1;

    index := a.words.count;
    while index > 0 {
        index -= 1;
        if a.words[index] != b.words[index] return ifx a.words[index] < b.words[index] then -1 else 1;
    }

    return 0;
}

nat_subtract :: (a: *Natural, b: Natural) {
    assert(nat_compare(a.*, b) >= 0);
    borrow: u64;

    for *word, index: a.words {
        sub := borrow;
        if index < b.words.count sub += cast(u64) b.words[index];

        original := cast(u64) word.*;

        word.* = cast,trunc(u32) (0x100000000 + original - sub);
        borrow = ifx original < sub then cast(u64) 1 else 0;
    }

    nat_trim(a);
}

nat_bit_count :: (value: Natural) -> s64 {
    if value.words.count == 0 return 0;

    count := (value.words.count - 1) * 32;
    top := value.words[value.words.count - 1];

    while top != 0 {
        count += 1;
        top >>= 1;
    }

    return count;
}

nat_divide_small :: (value: *Natural, divisor: u32) -> u32 {
    remainder: u64;
    index := value.words.count;

    while index > 0 {
        index -= 1;
        combined := (remainder << 32) | cast(u64) value.words[index];
        value.words[index] = cast(u32) (combined / cast(u64) divisor);
        remainder = combined % cast(u64) divisor;
    }

    nat_trim(value);

    return cast(u32) remainder;
}

nat_decimal :: (value: *Natural) -> string {
    if value.words.count == 0 return copy_string("0");

    chunks: [..] u32;

    defer array_free(chunks);
    while value.words.count > 0 array_add(*chunks, nat_divide_small(value, 1000000000));

    builder: String_Builder;

    defer free_buffers(*builder);
    index := chunks.count;
    while index > 0 {
        index -= 1;
        format: FormatInt;
        if index != chunks.count - 1 format.minimum_digits = 9;
        print_u64_base_n(*builder, cast(u64) chunks[index], format);
    }

    return builder_to_string(*builder);
}

#scope_file
round_decimal :: (digits: string, keep: s64) -> string {
    retained := max(keep, cast(s64) 0);
    up := false;

    if keep >= 0 && keep < digits.count {
        discarded := digits[keep];

        up = discarded > #char "5";

        if discarded == #char "5" {
            up = keep > 0 && (digits[keep - 1] & 1) != 0;

            for i: keep + 1..digits.count - 1 if digits[i] != #char "0" {
                up = true;
                break;
            }
        }
    }

    if retained == 0 return copy_string(ifx up then "1" else "0");

    result := alloc_string(retained + 1);
    result[0] = 48;
    for i: 0..retained - 1 result[i + 1] = ifx i < digits.count then digits[i] else cast(u8) 48;

    index := retained;
    while up && index > 0 {
        if result[index] == #char "9" {
            result[index] = 48;
            index -= 1;
        } else {
            result[index] += 1;
            up = false;
        }
    }

    if up result[0] = 49;
    else {
        for i: 0..retained - 1 result[i] = result[i + 1];
        result.count = retained;
    }

    return result;
}

decimal_layout :: (digits: string, fraction: s64) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    integer := digits.count - fraction;
    if integer <= 0 {
        append(*builder, "0.");
        formatter_repeat(*builder, 48, -integer);
        append(*builder, digits);
    } else {
        append(*builder, digits.data, integer);

        if fraction > 0 {
            append(*builder, cast(u8) 46);
            append(*builder, digits.data + integer, fraction);
        }
    }

    return builder_to_string(*builder);
}

scientific_layout :: (digits: string, exponent: s64) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    append(*builder, digits[0]);

    if digits.count > 1 {
        append(*builder, cast(u8) 46);
        append(*builder, digits.data + 1, digits.count - 1);
    }

    append(*builder, ifx exponent < 0 then "e-" else "e+");
    magnitude := ifx exponent < 0 then -exponent else exponent;

    print_u64_base_n(*builder, cast(u64) magnitude, FormatInt.{ minimum_digits = 2 });

    return builder_to_string(*builder);
}

trim_fraction :: (text: string) -> string {
    text := text;
    end := text.count;
    point: s64 = -1;

    for byte, index: text {
        if byte == #char "." point = index;

        if byte == #char "e" {
            end = index;
            break;
        }
    }

    if point < 0 return text;

    kept := end;
    while kept > point + 1 && text[kept - 1] == #char "0" kept -= 1;
    if kept == point + 1 kept = point;
    for i: 0..text.count - end - 1 text[kept + i] = text[end + i];

    text.count -= end - kept;

    return text;
}

digit_value :: (byte: u8) -> u32 {
    if byte >= #char "0" && byte <= #char "9" return cast(u32) (byte - #char "0");
    lower := to_lower(byte);
    if lower >= #char "a" && lower <= #char "f" return cast(u32) (lower - #char "a" + 10);
    return 255;
}

word_at :: (text: string, cursor: s64, word: string) -> bool {
    if cursor + word.count > text.count return false;
    for byte, index: word if to_lower(text[cursor + index]) != byte return false;
    return true;
}

// The bits of a float of up to 128 bits, as two words: parsing needs no 128-bit arithmetic, which
// not every backend has.
Float_Bits :: struct {
    low: u64;
    high: u64;
}

operator | :: (a: Float_Bits, b: Float_Bits) -> Float_Bits {
    return .{ a.low | b.low, a.high | b.high };
}

// 2^n, for n below 128.
bit_value :: (n: s64) -> Float_Bits {
    if n < 64 return .{ low = (cast(u64) 1) << n };
    return .{ high = (cast(u64) 1) << (n - 64) };
}

// The bits of `value` from bit `n` up, for an exponent field.
shifted_bits :: (value: u64, n: s64) -> Float_Bits {
    if n >= 64 return .{ high = value << (n - 64) };
    if n == 0 return .{ low = value };
    return .{ low = value << n, high = value >> (64 - n) };
}

// The bit layout of a binary float format, and the decimal exponents past which a number is
// certainly infinite or zero in it.
Float_Layout :: struct {
    mantissa_bits: s64;
    bias: s64;
    sign: Float_Bits;
    infinity: Float_Bits;
    quiet_nan: Float_Bits;
    decimal_high: s64;
    decimal_low: s64;
}

float_layout :: ($T: Type) -> Float_Layout {
    #if T == float32 return .{ 23, 127, .{ low = 1 << 31 }, .{ low = 0xff << 23 }, .{ low = 0x1ff << 22 }, 40, -47 };
    #if T == float64 return .{ 52, 1023, .{ low = 1 << 63 }, .{ low = 0x7ff << 52 }, .{ low = 0xfff << 51 }, 310, -325 };
    #if T == float128 return .{ 112, 16383, .{ high = 1 << 63 }, .{ high = 0x7fff << 48 }, .{ high = 0xffff << 47 }, 4934, -4967 };
}

float_bits :: (bits: Float_Bits, $T: Type) -> T {
    #if T == float128 return (cast(*float128) *bits).*;
    else #if T == float64 return (cast(*float64) *bits.low).*;
    else {
        narrow := cast,trunc(u32) bits.low;
        return (cast(*float32) *narrow).*;
    }
}

rational_bits :: (numerator: *Natural, denominator: *Natural, $T: Type) -> Float_Bits #no_aoc {
    layout := float_layout(T);
    mantissa_bits := layout.mantissa_bits;
    bias := layout.bias;
    minimum := 1 - bias;
    infinity := layout.infinity;
    exponent := nat_bit_count(numerator.*) - nat_bit_count(denominator.*);
    shifted := ifx exponent >= 0 then nat_copy(denominator.*) else nat_copy(numerator.*);

    defer array_free(shifted.words);
    nat_shift(*shifted, ifx exponent >= 0 then exponent else -exponent);
    if (ifx exponent >= 0 then nat_compare(numerator.*, shifted) else nat_compare(shifted, denominator.*)) < 0 exponent -= 1;
    if exponent > bias return infinity;
    if exponent < minimum - mantissa_bits - 1 return .{};

    unit := max(exponent - mantissa_bits, minimum - mantissa_bits);
    if unit < 0 nat_shift(numerator, -unit);
    else nat_shift(denominator, unit);

    quotient: Float_Bits;
    bit := nat_bit_count(numerator.*) - nat_bit_count(denominator.*);

    assert(bit < 128);

    while bit >= 0 {
        array_free(shifted.words);
        shifted = nat_copy(denominator.*);
        nat_shift(*shifted, bit);

        if nat_compare(numerator.*, shifted) >= 0 {
            nat_subtract(numerator, shifted);
            quotient = quotient | bit_value(bit);
        }

        bit -= 1;
    }

    nat_shift(numerator, 1);
    comparison := nat_compare(numerator.*, denominator.*);
    if comparison > 0 || (comparison == 0 && (quotient.low & 1) != 0) {
        quotient.low += 1;
        if quotient.low == 0 quotient.high += 1;
    }

    if exponent < minimum return quotient;

    top := bit_value(mantissa_bits + 1);

    if quotient.low == top.low && quotient.high == top.high {
        quotient = bit_value(mantissa_bits);
        exponent += 1;
    }

    if exponent > bias return infinity;

    // The leading bit, at `mantissa_bits`, gives way to the exponent field.
    fraction := quotient;
    if mantissa_bits < 64 fraction.low &= ~((cast(u64) 1) << mantissa_bits);
    else fraction.high &= ~((cast(u64) 1) << (mantissa_bits - 64));

    return shifted_bits(cast(u64) (exponent + bias), mantissa_bits) | fraction;
}
