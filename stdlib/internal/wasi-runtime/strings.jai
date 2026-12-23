// The C library's string, search and sort functions that C code linked into a wasm program calls
// (FreeType, for one). Each follows its description in the C standard; bytes compare as
// `unsigned char`.

// The first of the `count` bytes at `bytes` equal to `value` (as an `unsigned char`), or null.
#program_export "memchr"
wasi_memchr :: (bytes: *void, value: s32, count: C_Size) -> *void #c_call {
    p := cast(*u8) bytes;
    wanted := cast,no_check(u8) value;

    for 0..cast(s64) count - 1 {
        if p[it] == wanted return p + it;
    }

    return null;
}

// Compares two terminated strings: below zero, zero or above zero as `a` sorts before, with or
// after `b`.
#program_export "strcmp"
wasi_strcmp :: (a: *u8, b: *u8) -> s32 #c_call {
    i := 0;
    while a[i] && a[i] == b[i] i += 1;
    return cast(s32) a[i] - cast(s32) b[i];
}

// `strcmp` of at most the first `count` bytes.
#program_export "strncmp"
wasi_strncmp :: (a: *u8, b: *u8, count: C_Size) -> s32 #c_call {
    for 0..cast(s64) count - 1 {
        if a[it] != b[it] return cast(s32) a[it] - cast(s32) b[it];
        if !a[it] break;
    }

    return 0;
}

// Copies the terminated string `source`, terminator included, to `destination`, and returns
// `destination`.
#program_export "strcpy"
wasi_strcpy :: (destination: *u8, source: *u8) -> *u8 #c_call {
    i := 0;

    while true {
        destination[i] = source[i];
        if !source[i] break;
        i += 1;
    }

    return destination;
}

// Copies at most `count` bytes of `source` to `destination` and fills the rest of the `count`
// with zeros. When `source` is `count` bytes or longer, no terminator is written.
#program_export "strncpy"
wasi_strncpy :: (destination: *u8, source: *u8, count: C_Size) -> *u8 #c_call {
    i: s64;
    n := cast(s64) count;

    while i < n && source[i] {
        destination[i] = source[i];
        i += 1;
    }

    while i < n {
        destination[i] = 0;
        i += 1;
    }

    return destination;
}

// Appends the terminated string `source` to the one at `destination`, and returns
// `destination`.
#program_export "strcat"
wasi_strcat :: (destination: *u8, source: *u8) -> *u8 #c_call {
    wasi_strcpy(destination + c_length(destination), source);
    return destination;
}

// The last `value` (as a `char`) in the terminated string `text`, or null. Zero finds the
// terminator.
#program_export "strrchr"
wasi_strrchr :: (text: *u8, value: s32) -> *u8 #c_call {
    wanted := cast,no_check(u8) value;
    found: *u8;
    i := 0;

    while true {
        if text[i] == wanted found = text + i;
        if !text[i] break;
        i += 1;
    }

    return found;
}

// The first place `needle` occurs in `haystack`, both terminated strings, or null. An empty
// needle is found at the start.
#program_export "strstr"
wasi_strstr :: (haystack: *u8, needle: *u8) -> *u8 #c_call {
    length := c_length(needle);
    if length == 0 return haystack;

    i := 0;

    while haystack[i] {
        if haystack[i] == needle[0] && bytes_equal(haystack + i, needle, length) return haystack + i;
        i += 1;
    }

    return null;
}

// The number at the start of `text`, in `base` (2 to 36, or 0 for C's prefixes: `0x` hex, `0`
// octal, else decimal), after any white space and a sign. `end`, when not null, gets where the
// number stopped, or `text` when there was none. Out of range gives the nearest `long` limit and
// sets `errno` to `ERANGE`.
#program_export "strtol"
wasi_strtol :: (text: *u8, end: **u8, base: s32) -> C_Signed_Size #c_call {
    LIMIT :: cast(C_Signed_Size) ((cast(u64) 1 << (size_of(C_Signed_Size) * 8 - 1)) - 1);

    i, radix, negative := number_start(text, base);

    if radix < 2 || radix > 36 {
        error_number = EINVAL;
        if end end.* = text;
        return 0;
    }

    // Accumulated as a negative number, which reaches the most negative `long` too.
    value: C_Signed_Size;
    floor := -LIMIT - 1;
    overflow := false;
    start := i;

    while digit_value(text[i]) < radix {
        digit := cast(C_Signed_Size) digit_value(text[i]);

        if value < (floor + digit) / cast(C_Signed_Size) radix overflow = true;
        else value = value * cast(C_Signed_Size) radix - digit;

        i += 1;
    }

    if end end.* = ifx i == start then text else text + i;

    if overflow {
        error_number = ERANGE;
        return ifx negative then floor else LIMIT;
    }

    if negative return value;

    if value == floor {
        error_number = ERANGE;
        return LIMIT;
    }

    return -value;
}

// As `strtol`, for an `unsigned long`: out of range gives its greatest value, and a minus sign
// negates the number as unsigned arithmetic does.
#program_export "strtoul"
wasi_strtoul :: (text: *u8, end: **u8, base: s32) -> C_Size #c_call {
    LIMIT :: cast,no_check(C_Size) 0xffff_ffff_ffff_ffff;

    i, radix, negative := number_start(text, base);

    if radix < 2 || radix > 36 {
        error_number = EINVAL;
        if end end.* = text;
        return 0;
    }

    value: C_Size;
    overflow := false;
    start := i;

    while digit_value(text[i]) < radix {
        digit := cast(C_Size) digit_value(text[i]);

        if value > (LIMIT - digit) / cast(C_Size) radix overflow = true;
        else value = value * cast(C_Size) radix + digit;

        i += 1;
    }

    if end end.* = ifx i == start then text else text + i;

    if overflow {
        error_number = ERANGE;
        return LIMIT;
    }

    return ifx negative && value then LIMIT - value + 1 else value;
}

// Where the digits of the number at the start of `text` begin, after white space, a sign and the
// prefix that `base` allows; the base they are in; and whether the sign is a minus.
number_start :: (text: *u8, base: s32) -> index: s64, radix: s64, negative: bool #no_context {
    i := 0;

    while text[i] == #char " " || (text[i] >= #char "\t" && text[i] <= #char "\r") i += 1;

    negative := false;

    if text[i] == #char "-" || text[i] == #char "+" {
        negative = text[i] == #char "-";
        i += 1;
    }

    radix := cast(s64) base;
    hex_prefix := text[i] == #char "0" && (text[i + 1] | 0x20) == #char "x" && digit_value(text[i + 2]) < 16;

    if (radix == 0 || radix == 16) && hex_prefix {
        radix = 16;
        i += 2;
    } else if radix == 0 {
        radix = ifx text[i] == #char "0" then 8 else 10;
    }

    return i, radix, negative;
}

// What a character is worth as a digit in bases up to 36; 36 or more for any other character.
digit_value :: (c: u8) -> s64 #no_context {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    lower := c | 0x20;
    if lower >= #char "a" && lower <= #char "z" return lower - #char "a" + 10;
    return 36;
}

// Sorts `count` elements of `size` bytes at `base` in place, in the order `compare` gives
// (below zero: the first argument goes first). A heap sort: no recursion and no memory.
#program_export "qsort"
wasi_qsort :: (base: *void, count: C_Size, size: C_Size, compare: (a: *void, b: *void) -> s32 #c_call) #c_call {
    n := cast(s64) count;
    width := cast(s64) size;
    bytes := cast(*u8) base;

    at :: (index: s64) -> *u8 #expand {
        return bytes + index * width;
    }

    swap :: (a: *u8, b: *u8, width: s64) #no_context {
        for 0..width - 1 {
            t := a[it];
            a[it] = b[it];
            b[it] = t;
        }
    }

    // Moves the element at `root` down until no child of it sorts after it, within `limit`.
    sift :: (root: s64, limit: s64) #expand {
        parent := root;

        while true {
            child := parent * 2 + 1;
            if child >= limit break;
            if child + 1 < limit && compare(at(child), at(child + 1)) < 0 child += 1;
            if compare(at(parent), at(child)) >= 0 break;

            swap(at(parent), at(child), width);
            parent = child;
        }
    }

    if n < 2 || width <= 0 return;

    for < 0..n / 2 - 1 sift(it, n);

    for < 1..n - 1 {
        swap(at(0), at(it), width);
        sift(0, it);
    }
}
