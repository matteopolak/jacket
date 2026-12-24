// Converting between Postgres values (text or binary, by type OID) and Jai values.

// The type OIDs this client knows by number. Other types (enums, domains, composites) get their
// OIDs when they are created, so they are only known by name.
Oid :: enum u32 {
    BOOL :: 16;
    BYTEA :: 17;
    CHAR :: 18;
    NAME :: 19;
    INT8 :: 20;
    INT2 :: 21;
    INT4 :: 23;
    TEXT :: 25;
    OID :: 26;
    JSON :: 114;
    JSON_ARRAY :: 199;
    FLOAT4 :: 700;
    FLOAT8 :: 701;
    UNKNOWN :: 705;
    BPCHAR :: 1042;
    VARCHAR :: 1043;
    DATE :: 1082;
    TIME :: 1083;
    TIMESTAMP :: 1114;
    TIMESTAMPTZ :: 1184;
    INTERVAL :: 1186;
    NUMERIC :: 1700;
    UUID :: 2950;
    JSONB :: 3802;

    BOOL_ARRAY :: 1000;
    BYTEA_ARRAY :: 1001;
    CHAR_ARRAY :: 1002;
    NAME_ARRAY :: 1003;
    INT2_ARRAY :: 1005;
    INT4_ARRAY :: 1007;
    TEXT_ARRAY :: 1009;
    BPCHAR_ARRAY :: 1014;
    VARCHAR_ARRAY :: 1015;
    INT8_ARRAY :: 1016;
    OID_ARRAY :: 1028;
    FLOAT4_ARRAY :: 1021;
    FLOAT8_ARRAY :: 1022;
    TIMESTAMP_ARRAY :: 1115;
    DATE_ARRAY :: 1182;
    TIME_ARRAY :: 1183;
    TIMESTAMPTZ_ARRAY :: 1185;
    INTERVAL_ARRAY :: 1187;
    NUMERIC_ARRAY :: 1231;
    UUID_ARRAY :: 2951;
    JSONB_ARRAY :: 3807;
}

// How a value travels on the wire: server text, or its binary form.
Format :: enum u16 {
    TEXT :: 0;
    BINARY :: 1;
}

#scope_module

// Sets `out` to the member of `T` whose Postgres label is `text`.
enum_from_label :: (text: string, out: *$T) -> bool {
    LABELS :: #run enum_labels(type_info(T));

    value, found := Text.enum_from_name(T, text, LABELS);

    if found out.* = value;

    return found;
}

// Whether a binary value of type `oid` has the layout of one of `types`. COPY sends no types (0),
// so there the layout is what the program says it is.
binary_is :: (oid: u32, types: ..Oid) -> bool {
    if !oid return true;

    for types if oid == xx it return true;

    return false;
}

// The other types that hold an unsigned integer: xid, cid, xid8 and the `reg` types (regproc,
// regprocedure, regoper, regoperator, regclass, regtype, regconfig, regdictionary, regnamespace,
// regrole, regcollation).
IDENTIFIER_OIDS :: u32.[28, 29, 5069, 24, 2202, 2203, 2204, 2205, 2206, 3734, 3769, 4089, 4096, 4191];

// Whether a binary value of type `oid` is an unsigned integer: an object id, a transaction id or
// a `reg` type.
is_binary_identifier :: (oid: u32) -> bool {
    if oid == xx Oid.OID return true;

    for IDENTIFIER_OIDS if it == oid return true;

    return false;
}

// The integer a binary int2, int4, int8 or object id holds.
decode_binary_integer :: (bytes: [] u8, oid: u32) -> s64, bool {
    identifier := is_binary_identifier(oid);

    if !identifier && !binary_is(oid, .INT2, .INT4, .INT8) return 0, false;

    if bytes.count == 2 return cast,no_check(s16) read_u16(bytes.data), true;
    if bytes.count == 4 && identifier return read_u32(bytes.data), true;
    if bytes.count == 4 return cast,no_check(s32) read_u32(bytes.data), true;
    if bytes.count == 8 return cast,no_check(s64) read_u64(bytes.data), true;

    return 0, false;
}

// Decodes one non-null value into `out`. Returns "" on success, otherwise why it failed.
decode :: (bytes: [] u8, format: Format, oid: u32, out: *$T, json: *Json_Layers = null) -> string {
    text := cast(string) bytes;
    binary := format == .BINARY;

    #if T == bool {
        if binary {
            if !binary_is(oid, .BOOL) return tprint("a binary % is not a bool", type_name(oid));
            if bytes.count != 1 return "a binary bool is one byte";
            out.* = bytes[0] != 0;
        } else {
            if text == "t" out.* = true;
            else if text == "f" out.* = false;
            else return tprint("\"%\" is not a bool", text);
        }

        return "";
    } else #if type_info(T).type == .ENUM {
        // A Postgres enum is its label in both formats.
        if enum_from_label(text, out) return "";

        return tprint("\"%\" is not a label of %", text, T);
    } else #if type_info(T).type == .INTEGER {
        value: s64;

        if binary {
            valid: bool;
            value, valid = decode_binary_integer(bytes, oid);
            if !valid return tprint("a binary % is not an integer", type_name(oid));
        } else {
            valid: bool;
            rest: string;
            value, valid, rest = string_to_int(text, 10, s64);
            if !valid || rest return tprint("\"%\" is not an integer", text);
        }

        info := cast(*Type_Info_Integer) type_info(T);
        bits := size_of(T) * 8;

        if bits < 64 {
            low := ifx info.signed then -(1 << (bits - 1)) else 0;
            high := ifx info.signed then (1 << (bits - 1)) - 1 else (1 << bits) - 1;
            if value < low || value > high return tprint("% does not fit in %", value, T);
        } else if !info.signed && value < 0 {
            return tprint("% does not fit in %", value, T);
        }

        out.* = cast,no_check(T) value;

        return "";
    } else #if type_info(T).type == .FLOAT {
        value: float64;

        if binary {
            if bytes.count == 4 && binary_is(oid, .FLOAT4) {
                bits := read_u32(bytes.data);
                value = (cast(*float32) *bits).*;
            } else if bytes.count == 8 && binary_is(oid, .FLOAT8) {
                bits := read_u64(bytes.data);
                value = (cast(*float64) *bits).*;
            } else if oid == xx Oid.NUMERIC {
                number: Numeric;
                why := decode_numeric_binary(bytes, *number);

                if why return why;

                valid: bool;
                value, valid = numeric_to_float64(number);
                if !valid return tprint("\"%\" is not a number", number.text);
            } else {
                // Integers convert, as their text does.
                integer, valid := decode_binary_integer(bytes, oid);
                if !oid || !valid return tprint("a binary % is not a float", type_name(oid));

                value = cast(float64) integer;
            }
        } else {
            if text == "NaN" value = FLOAT64_NAN;
            else if text == "Infinity" value = FLOAT64_INFINITY;
            else if text == "-Infinity" value = -FLOAT64_INFINITY;
            else {
                valid: bool;
                rest: string;
                value, valid, rest = string_to_float64(text);
                if !valid || rest return tprint("\"%\" is not a number", text);
            }
        }

        out.* = cast(T) value;

        return "";
    } else #if #run is_json(T) {
        document, why := json_document(bytes, format, oid);
        if why return why;

        #if type_of(out.value) == Json_Raw {
            out.value.text = document;
            return "";
        }

        layers: Json_Layers;
        if json layers = json.*;

        value, error := Json_Module.from_json(type_of(out.value), document, module_json_options(layers, T.OPTIONS));

        if error.kind != .NONE {
            json_why := tprint("at %: %", Json_Module.json_path_text(error), error.message);
            return json_why;
        }

        out.value = value;

        return "";
    } else #if T == Json_Raw {
        document, why := json_document(bytes, format, oid);
        out.text = document;

        return why;
    } else #if T == string {
        if binary {
            if oid == xx Oid.JSONB {
                document, why := json_document(bytes, format, oid);
                if why return why;
                text = document;
            } else if oid && !is_text_like(oid) {
                return tprint("binary % is not text; read it as [] u8, or use text results", type_name(oid));
            }
        }

        // The text form of the "char" byte 0 is an empty string.
        if binary && oid == xx Oid.CHAR && bytes.count == 1 && bytes[0] == 0 text = "";

        out.* = text;

        return "";
    } else #if T == [] u8 {
        if !binary && oid == xx Oid.BYTEA {
            decoded, why := decode_bytea_text(text);
            if why return why;
            out.* = decoded;
        } else {
            out.* = bytes;
        }

        return "";
    } else #if T == Sql_Uuid {
        if binary {
            if !binary_is(oid, .UUID) return tprint("a binary % is not a uuid", type_name(oid));
            if bytes.count != 16 return "a binary uuid is 16 bytes";
            memcpy(out.bytes.data, bytes.data, 16);
        } else {
            valid: bool;
            out.*, valid = parse_uuid(text);
            if !valid return tprint("\"%\" is not a uuid", text);
        }

        return "";
    } else #if T == Timestamp || T == Local_Timestamp {
        if binary {
            // A wall-clock reading is not an instant's, but an instant can be read from either.
            fits := binary_is(oid, .TIMESTAMP);

            #if T == Timestamp fits = binary_is(oid, .TIMESTAMP, .TIMESTAMPTZ);
            if !fits return tprint("a binary % is not a %", type_name(oid), T);
            if bytes.count != 8 return "a binary timestamp is 8 bytes";

            out.microseconds = cast,no_check(s64) read_u64(bytes.data);

            return "";
        }

        valid: bool;
        out.microseconds, valid = parse_timestamp_text(text, T == Timestamp);
        if !valid return tprint("\"%\" is not a timestamp", text);

        return "";
    } else #if T == Sql_Date {
        if binary {
            if !binary_is(oid, .DATE) return tprint("a binary % is not a date", type_name(oid));
            if bytes.count != 4 return "a binary date is 4 bytes";
            out.days = cast,no_check(s32) read_u32(bytes.data);
            return "";
        }

        days, valid := parse_date_text(text);
        if !valid return tprint("\"%\" is not a date", text);

        out.days = days;

        return "";
    } else #if T == Sql_Time {
        if binary {
            if !binary_is(oid, .TIME) return tprint("a binary % is not a time", type_name(oid));
            if bytes.count != 8 return "a binary time is 8 bytes";
            out.microseconds = cast,no_check(s64) read_u64(bytes.data);
            return "";
        }

        r := text;
        valid := parse_clock(*r, *out.microseconds);

        if !valid || r return tprint("\"%\" is not a time", text);

        return "";
    } else #if T == Sql_Interval {
        if binary {
            if !binary_is(oid, .INTERVAL) return tprint("a binary % is not an interval", type_name(oid));
            if bytes.count != 16 return "a binary interval is 16 bytes";

            out.microseconds = cast,no_check(s64) read_u64(bytes.data);
            out.days = cast,no_check(s32) read_u32(bytes.data + 8);
            out.months = cast,no_check(s32) read_u32(bytes.data + size_of(s64) + size_of(s32));

            return "";
        }

        // Servers from 17 have interval infinities: every field at its limit.
        if text == "infinity" {
            out.* = .{ S32_MAX, S32_MAX, S64_MAX };
            return "";
        }

        if text == "-infinity" {
            out.* = .{ S32_MIN, S32_MIN, S64_MIN };
            return "";
        }

        if !parse_interval_text(text, out) return tprint("\"%\" is not an interval in IntervalStyle postgres", text);

        return "";
    } else #if T == Numeric {
        if binary {
            if !binary_is(oid, .NUMERIC) return tprint("a binary % is not a numeric", type_name(oid));
            return decode_numeric_binary(bytes, out);
        }

        out.text = text;

        return "";
    } else #if type_info(T).type == .ARRAY {
        if binary return decode_array_binary(bytes, out, json);
        return decode_array_text(text, oid, out, json);
    } else {
        #assert false "Postgres cannot decode into this type";
        return "";
    }
}

is_text_like :: (oid: u32) -> bool {
    o := cast(Oid) oid;
    return o == .TEXT || o == .VARCHAR || o == .BPCHAR || o == .NAME || o == .CHAR || o == .JSON || o == .UNKNOWN;
}

// Array type OIDs and their element type OIDs, for the types this client knows.
ARRAY_TYPES :: struct {
    array: Oid;
    element: Oid;
} .[
    .{ .BOOL_ARRAY, .BOOL }, .{ .BYTEA_ARRAY, .BYTEA }, .{ .INT2_ARRAY, .INT2 }, .{ .INT4_ARRAY, .INT4 },
    .{ .INT8_ARRAY, .INT8 }, .{ .TEXT_ARRAY, .TEXT }, .{ .VARCHAR_ARRAY, .VARCHAR },
    .{ .FLOAT4_ARRAY, .FLOAT4 }, .{ .FLOAT8_ARRAY, .FLOAT8 }, .{ .TIMESTAMP_ARRAY, .TIMESTAMP },
    .{ .TIMESTAMPTZ_ARRAY, .TIMESTAMPTZ }, .{ .DATE_ARRAY, .DATE }, .{ .NUMERIC_ARRAY, .NUMERIC },
    .{ .UUID_ARRAY, .UUID }, .{ .JSON_ARRAY, .JSON }, .{ .JSONB_ARRAY, .JSONB },
    .{ .CHAR_ARRAY, .CHAR }, .{ .NAME_ARRAY, .NAME }, .{ .BPCHAR_ARRAY, .BPCHAR }, .{ .OID_ARRAY, .OID },
    .{ .TIME_ARRAY, .TIME }, .{ .INTERVAL_ARRAY, .INTERVAL },
];

element_oid :: (array_oid: u32) -> u32 {
    for ARRAY_TYPES if it.array == xx array_oid return xx it.element;
    return 0;
}

array_oid_of :: (element: u32) -> u32 {
    for ARRAY_TYPES if it.element == xx element return xx it.array;
    return 0;
}

type_name :: (oid: u32) -> string {
    names :: string.[
        "bool", "bytea", "char", "name", "int8", "int2", "int4", "text", "oid", "json", "float4",
        "float8", "unknown", "bpchar", "varchar", "date", "time", "timestamp", "timestamptz",
        "interval", "numeric", "uuid", "jsonb",
    ];
    oids :: u32.[16, 17, 18, 19, 20, 21, 23, 25, 26, 114, 700, 701, 705, 1042, 1043, 1082, 1083, 1114, 1184, 1186, 1700, 2950, 3802];

    for oids if it == oid return names[it_index];
    if element_oid(oid) return tprint("%[]", type_name(element_oid(oid)));

    return tprint("type %", oid);
}

decode_array_binary :: (bytes: [] u8, out: *[] $Element, json: *Json_Layers) -> string {
    r := Cursor.{ data = bytes };
    dimensions := get_s32(*r);

    get_s32(*r); // has nulls
    element := get_u32(*r);
    count: s64;

    if dimensions == 1 {
        count = get_s32(*r);
        get_s32(*r); // lower bound
    } else if dimensions > 1 {
        return "multi-dimensional arrays are not supported";
    }

    if r.bad || count < 0 return "a malformed binary array";

    // Each element has at least its 4-byte length: a count the data cannot hold is never allocated.
    if count > (r.data.count - r.at) / 4 return "a truncated binary array";

    result := NewArray(count, Element);
    failed := true;

    defer if failed array_free(result);

    for *result {
        length := get_s32(*r);

        if r.bad return "a truncated binary array";

        if length < 0 {
            #if #run is_nullable(Element) {
                it.null = true;
                continue;
            } else {
                return tprint("element % is NULL; read the array as [] Nullable(%)", it_index + 1, Element);
            }
        }

        value := get_bytes(*r, length);

        if r.bad return "a truncated binary array";

        #if #run is_nullable(Element) why := decode(value, .BINARY, element, *it.value, json);
        else why := decode(value, .BINARY, element, it, json);
        if why return tprint("element %: %", it_index + 1, why);
    }

    failed = false;
    out.* = result;

    return "";
}

decode_array_text :: (text: string, oid: u32, out: *[] $Element, json: *Json_Layers) -> string {
    element := element_oid(oid);
    r := text;

    // Arrays with lower bounds other than 1 start with "[l:u]=".
    if begins_with(r, "[") {
        equals := find_index_from_left(r, #char "=");
        if equals < 0 return "a malformed array";
        r = advance(r, equals + 1);
    }

    if !begins_with(r, "{") || !ends_with(r, "}") return tprint("\"%\" is not an array", text);

    r = slice(r, 1, r.count - 2);

    items: [..] Element;

    while r {
        quoted := false;
        value: string;

        if r[0] == #char "{" return "multi-dimensional arrays are not supported";

        if r[0] == #char "\"" {
            quoted = true;
            i := 1;
            needs_copy := false;

            while i < r.count && r[i] != #char "\"" {
                if r[i] == #char "\\" {
                    needs_copy = true;
                    i += 1;
                }

                i += 1;
            }

            if i >= r.count return "an unterminated quoted array element";

            value = slice(r, 1, i - 1);
            if needs_copy value = unescape_array_element(value);

            r = advance(r, i + 1);
        } else {
            comma := find_index_from_left(r, #char ",");
            value = ifx comma < 0 then r else slice(r, 0, comma);
            r = advance(r, value.count);
            value = trim(value);
        }

        if begins_with(r, ",") r = advance(r, 1);

        item: Element;

        if !quoted && to_lower_copy(value,, temp) == "null" {
            #if #run is_nullable(Element) {
                item.null = true;
            } else {
                return tprint("element % is NULL; read the array as [] Nullable(%)", items.count + 1, Element);
            }
        } else {
            #if #run is_nullable(Element) why := decode(cast([] u8) value, .TEXT, element, *item.value, json);
            else why := decode(cast([] u8) value, .TEXT, element, *item, json);
            if why return tprint("element %: %", items.count + 1, why);
        }

        array_add(*items, item);
    }

    out.* = items;

    return "";
}

unescape_array_element :: (text: string) -> string {
    out := alloc_string(text.count);
    count := 0;
    i := 0;

    while i < text.count {
        if text[i] == #char "\\" && i + 1 < text.count i += 1;
        out[count] = text[i];
        count += 1;
        i += 1;
    }

    out.count = count;

    return out;
}

decode_bytea_text :: (text: string) -> [] u8, string {
    if !begins_with(text, "\\x") return .[], "bytea text is not in hex format (set bytea_output = 'hex')";

    digits := advance(text, 2);
    if digits.count % 2 return .[], "odd-length bytea hex";

    out := NewArray(digits.count / 2, u8, initialize = false);
    for 0..out.count - 1 {
        high := Text.hex_digit(digits[it * 2]);
        low := Text.hex_digit(digits[it * 2 + 1]);
        if high < 0 || low < 0 return .[], "bad bytea hex";
        out[it] = cast(u8) (high * 16 + low);
    }

    return out, "";
}

NUMERIC_BASE :: 10_000;
MICROSECOND_DIGITS :: 6;

// Binary numeric: digit count, weight (of the first digit, in base 10000), sign, display scale,
// then the base-10000 digits.
decode_numeric_binary :: (bytes: [] u8, out: *Numeric) -> string {
    r := Cursor.{ data = bytes };
    count := cast(s64) get_u16(*r);
    weight := cast(s64) get_s16(*r);
    sign := get_u16(*r);
    scale := cast(s64) get_u16(*r);

    if r.bad return "a truncated numeric";

    if sign == 0xc000 {
        out.text = "NaN";
        return "";
    }

    if sign == 0xd000 {
        out.text = "Infinity";
        return "";
    }

    if sign == 0xf000 {
        out.text = "-Infinity";
        return "";
    }

    if 8 + count * 2 > bytes.count return "a malformed numeric";

    digits := bytes.data + 8;

    for 0..count - 1 {
        if read_u16(digits + it * 2) >= NUMERIC_BASE return "a malformed numeric";
    }

    // The text is written straight into one buffer: a sign, the whole part (the first group as
    // it is, the rest four digits each), then `scale` digits of the groups after the point.
    whole_digits := ifx weight < 0 then 1 else 4 * (weight + 1);
    size := 1 + whole_digits + 1 + scale + 4;
    text := NewArray(size, u8,, temp);
    at := 0;

    if sign == 0x4000 && count > 0 {
        text[at] = #char "-";
        at += 1;
    }

    if weight < 0 {
        text[at] = #char "0";
        at += 1;
    } else {
        for i: 0..weight {
            d := ifx i < count then cast(s64) read_u16(digits + i * 2) else 0;

            if i == 0 {
                at += write_decimal(text.data + at, d);
            } else {
                at += write_group(text.data + at, d, 4);
            }
        }
    }

    if scale > 0 {
        text[at] = #char ".";
        at += 1;
        written := 0;
        j := 1;

        while written < scale {
            index := weight + j;
            d := ifx index >= 0 && index < count then cast(s64) read_u16(digits + index * 2) else 0;
            take := min(4, scale - written);

            write_group(text.data + at, d, take);
            at += take;
            written += take;
            j += 1;
        }
    }

    out.text = .{ at, text.data };

    return "";
}

// `value` (below 10000) in decimal without padding; returns the digits written.
write_decimal :: (at: *u8, value: s64) -> s64 {
    if value >= 1000 return write_group(at, value, 4);

    count := 1;
    if value >= 100 count = 3;
    else if value >= 10 count = 2;

    rest := value;
    index := count - 1;

    while index >= 0 {
        at[index] = cast(u8) (#char "0" + rest % 10);
        rest /= 10;
        index -= 1;
    }

    return count;
}

// The first `take` digits of `value` (below 10000) written as four digits with leading zeros;
// returns `take`.
write_group :: (at: *u8, value: s64, take: s64) -> s64 {
    digits: [4] u8;
    rest := value;

    index := 3;

    while index >= 0 {
        digits[index] = cast(u8) (#char "0" + rest % 10);
        rest /= 10;
        index -= 1;
    }

    memcpy(at, digits.data, take);

    return take;
}

// The binary form of a numeric given as text: "-12.50", "0", "NaN", "Infinity", "-Infinity".
// Digits are base 10000, so both parts are padded to whole groups of four decimal digits.
numeric_binary :: (text: string) -> string, string {
    out: [..] u8;
    out.allocator = temp;

    if text == "NaN" || text == "Infinity" || text == "-Infinity" {
        sign: u16 = 0xc000;
        if text == "Infinity" sign = 0xd000;
        else if text == "-Infinity" sign = 0xf000;

        put_u16(*out, 0);
        put_u16(*out, 0);
        put_u16(*out, sign);
        put_u16(*out, 0);

        return cast(string) out, "";
    }

    r := text;
    negative := begins_with(r, "-");

    if negative || begins_with(r, "+") r = advance(r, 1);

    dot := find_index_from_left(r, #char ".");
    whole := ifx dot < 0 then r else slice(r, 0, dot);
    fraction := ifx dot < 0 then "" else advance(r, dot + 1);

    if !whole && !fraction return "", tprint("\"%\" is not a numeric", text);

    for whole if it < #char "0" || it > #char "9" return "", tprint("\"%\" is not a numeric", text);
    for fraction if it < #char "0" || it > #char "9" return "", tprint("\"%\" is not a numeric", text);

    // Every group of four digits, the whole part right-aligned and the fraction left-aligned.
    groups: [..] s64;
    groups.allocator = temp;
    lead := (4 - whole.count % 4) % 4;
    weight := (whole.count + lead) / 4 - 1;

    for 0..(whole.count + lead) / 4 - 1 {
        value := 0;

        for k: 0..3 {
            at := it * 4 + k - lead;
            value = value * 10 + ifx at >= 0 then whole[at] - #char "0" else 0;
        }

        array_add(*groups, value);
    }

    for 0..(fraction.count + 3) / 4 - 1 {
        value := 0;

        for k: 0..3 {
            at := it * 4 + k;
            value = value * 10 + ifx at < fraction.count then fraction[at] - #char "0" else 0;
        }

        array_add(*groups, value);
    }

    first := 0;

    while first < groups.count && groups[first] == 0 {
        first += 1;
        weight -= 1;
    }

    last := groups.count;
    while last > first && groups[last - 1] == 0 last -= 1;

    count := last - first;
    if !count weight = 0;

    // Postgres's own limits, which its 16-bit fields cannot go past: 131072 digits before the
    // point and 16383 after it.
    if weight > 0x7fff || fraction.count > 0x3fff return "", "a numeric has too many digits";

    put_u16(*out, cast(u16) count);
    put_u16(*out, cast,no_check(u16) weight);
    put_u16(*out, ifx negative && count > 0 then cast(u16) 0x4000 else 0);
    put_u16(*out, cast(u16) fraction.count);

    for first..last - 1 put_u16(*out, cast(u16) groups[it]);

    return cast(string) out, "";
}

// "2024-01-31" or "2024-01-31 BC", "infinity", "-infinity".
parse_date_text :: (text: string) -> s32, bool {
    if text == "infinity" return DATE_INFINITY, true;
    if text == "-infinity" return DATE_MINUS_INFINITY, true;

    r := text;
    year, month, day: s64;

    if !parse_ymd(*r, *year, *month, *day) return 0, false;

    if r == " BC" {
        year = 1 - year;
        r = "";
    }

    if r return 0, false;

    return date_from_civil(year, month, day).days, true;
}

// "2024-01-31 13:45:00.123456+05:30", with an offset only for timestamptz; " BC" may follow.
parse_timestamp_text :: (text: string, zoned: bool) -> s64, bool {
    if text == "infinity" return TIMESTAMP_INFINITY, true;
    if text == "-infinity" return TIMESTAMP_MINUS_INFINITY, true;

    r := text;
    year, month, day: s64;

    if !parse_ymd(*r, *year, *month, *day) return 0, false;
    if !r || (r[0] != #char " " && r[0] != #char "T") return 0, false;

    r = advance(r, 1);
    clock: s64;
    if !parse_clock(*r, *clock) return 0, false;

    offset := 0;

    if zoned && r && (r[0] == #char "+" || r[0] == #char "-") {
        negative := r[0] == #char "-";

        r = advance(r, 1);
        hours, minutes, seconds: s64;
        if !parse_digits(*r, 2, *hours) return 0, false;

        if begins_with(r, ":") {
            r = advance(r, 1);
            if !parse_digits(*r, 2, *minutes) return 0, false;

            if begins_with(r, ":") {
                r = advance(r, 1);
                if !parse_digits(*r, 2, *seconds) return 0, false;
            }
        }

        offset = ((hours * 60 + minutes) * 60 + seconds) * 1_000_000;
        if negative offset = -offset;
    }

    if r == " BC" {
        year = 1 - year;
        r = "";
    }

    if r return 0, false;

    days := cast(s64) date_from_civil(year, month, day).days;

    return days * MICROSECONDS_PER_DAY + clock - offset, true;
}

parse_ymd :: (r: *string, year: *s64, month: *s64, day: *s64) -> bool {
    dash := find_index_from_left(r.*, #char "-");
    if dash < 4 return false;

    valid: bool;
    rest: string;
    year.*, valid, rest = string_to_int(slice(r.*, 0, dash), 10, s64);
    if !valid || rest return false;

    r.* = advance(r.*, dash + 1);
    if !parse_digits(r, 2, month) || !begins_with(r.*, "-") return false;

    r.* = advance(r.*, 1);

    return parse_digits(r, 2, day);
}

// "HH:MM:SS" with an optional fraction, into microseconds. Hours may have more than two digits.
parse_clock :: (r: *string, out: *s64) -> bool {
    colon := find_index_from_left(r.*, #char ":");
    if colon < 1 return false;

    hours, valid, rest := string_to_int(slice(r.*, 0, colon), 10, s64);
    if !valid || rest || hours < 0 return false;

    r.* = advance(r.*, colon + 1);
    minutes, seconds: s64;
    if !parse_digits(r, 2, *minutes) || !begins_with(r.*, ":") return false;

    r.* = advance(r.*, 1);
    if !parse_digits(r, 2, *seconds) return false;

    fraction := 0;

    if begins_with(r.*, ".") {
        r.* = advance(r.*, 1);
        scale := 100_000;
        digits := 0;

        while r.count && r.*[0] >= #char "0" && r.*[0] <= #char "9" {
            if digits < MICROSECOND_DIGITS fraction += (r.*[0] - #char "0") * scale;
            scale /= 10;
            digits += 1;
            r.* = advance(r.*, 1);
        }

        if !digits return false;
    }

    out.* = ((hours * 60 + minutes) * 60 + seconds) * 1_000_000 + fraction;

    return true;
}

parse_digits :: (r: *string, count: s64, out: *s64) -> bool {
    if r.count < count return false;

    value := 0;

    for 0..count - 1 {
        c := r.*[it];
        if c < #char "0" || c > #char "9" return false;
        value = value * 10 + c - #char "0";
    }

    out.* = value;
    r.* = advance(r.*, count);

    return true;
}

// IntervalStyle postgres: "1 year 2 mons -3 days +04:05:06.5", "00:00:00", "-1 days".
parse_interval_text :: (text: string, out: *Sql_Interval) -> bool {
    out.* = .{};
    r := text;
    while r {
        r = trim_left(r);
        if !r break;

        // A clock part: optional sign, then HH:MM:SS.
        word_end := find_index_from_left(r, #char " ");
        word := ifx word_end < 0 then r else slice(r, 0, word_end);

        if contains(word, ":") {
            negative := begins_with(word, "-");
            clock_text := word;

            if begins_with(clock_text, "-") || begins_with(clock_text, "+") clock_text = advance(clock_text, 1);

            clock: s64;
            if !parse_clock(*clock_text, *clock) || clock_text return false;

            out.microseconds += ifx negative then -clock else clock;
            r = advance(r, word.count);
            continue;
        }

        value, valid, rest := string_to_int(word, 10, s64);
        if !valid || rest return false;

        r = trim_left(advance(r, word.count));
        unit_end := find_index_from_left(r, #char " ");
        unit := ifx unit_end < 0 then r else slice(r, 0, unit_end);

        r = advance(r, unit.count);
        if unit == "year" || unit == "years" out.months += cast(s32) (value * MONTHS_PER_YEAR);
        else if unit == "mon" || unit == "mons" out.months += cast(s32) value;
        else if unit == "day" || unit == "days" out.days += cast(s32) value;
        else return false;
    }

    return true;
}

// One parameter, ready for Parse (its OID) and Bind (its format and bytes).
Param :: struct {
    oid: u32;
    format: Format;
    null: bool;
    data: string; // in temporary storage
}

// Picks a format and OID for one argument. Plain numbers, strings and bools go as text with OID
// 0, so the server infers the type from the query; types whose meaning would be lost as text
// (bytea, floats, uuid, dates and times, arrays) go as binary with their OID.
//
// The types in PLAIN_TYPES, and arrays of them, are sent by the encoder written for the type
// (encoders.jai). The rest (enums, `Sql_Json(T)`, a `Nullable` of those, other arrays) are read from
// their type information here.
encode_param :: (value: Any) -> Param, string {
    info := value.type;
    data := value.value_pointer;

    param, why, handled := any_param(value);

    if handled return param, why;

    if is_json_info(info) {
        // No type OID: the server reads the text as json or jsonb, whichever the statement wants.
        text, json_why := json_parameter_text(value);
        return .{ data = text }, json_why;
    }

    if is_nullable_info(info) {
        s := cast(*Type_Info_Struct) info;
        null_member, inner_member: *Type_Info_Struct_Member;

        for *s.members {
            if it.name == "null" null_member = it;
            if it.name == "value" inner_member = it;
        }

        if (cast(*bool) (data + null_member.offset_in_bytes)).* return .{ null = true }, "";

        return encode_param(Any.{ inner_member.type, data + inner_member.offset_in_bytes });
    }

    if info.type == .ARRAY {
        array := cast(*Type_Info_Array) info;
        if array.element_type == type_info(u8) {
            return .{ oid = xx Oid.BYTEA, format = .BINARY, data = cast(string) any_array_view(value) }, "";
        }

        if array.element_type.type == .ENUM return encode_enum_array(value);

        array_param, array_why, array_handled := any_array_param(value);
        if array_handled return array_param, array_why;

        return encode_array(value);
    }

    if info.type == .ENUM {
        // Sent as text with no type, so the server reads it as the enum the statement wants.
        label, found := enum_value_label(value);
        if !found return .{}, tprint("% holds a value that is none of its members", type_to_string(info,, temp));

        return .{ data = label }, "";
    }

    return .{}, tprint("Postgres has no encoding for parameters of type %", type_to_string(info,, temp));
}

// An `Any` holding one of PLAIN_TYPES, sent by the encoder written for its type. `handled` is
// false for any other type.
any_param :: (value: Any) -> Param, string, bool {
    info := value.type;

    #insert -> string {
        return param_cases();
    };

    return .{}, "", false;
}

// An `Any` holding an array of PLAIN_TYPES (or a `Nullable` of one), sent by the array encoder
// written for the element type. `handled` is false for any other element type.
any_array_param :: (value: Any) -> Param, string, bool {
    array := cast(*Type_Info_Array) value.type;
    view := any_array_view(value);
    element := array.element_type;
    count := view.count / element.runtime_size;

    #insert -> string {
        return array_cases();
    };

    return .{}, "", false;
}

// The binary form of an `Any` holding one of PLAIN_TYPES, written to `out`, and its OID.
// `handled` is false for any other type.
any_put_scalar :: (out: *[..] u8, value: Any) -> Oid, string, bool {
    info := value.type;

    #insert -> string {
        return scalar_cases();
    };

    return cast(Oid) 0, "", false;
}

// A one-dimensional binary array of elements whose types are only known as type information: the
// element types that have no encoder written for them. Each element is a length and its binary form.
encode_array :: (value: Any) -> Param, string {
    array := cast(*Type_Info_Array) value.type;
    view := any_array_view(value);
    count := view.count / array.element_type.runtime_size;
    element_info := array.element_type;
    nullable := is_nullable_info(element_info);
    inner_info := element_info;
    null_offset, inner_offset: s64;

    if nullable {
        for (cast(*Type_Info_Struct) element_info).members {
            if it.name == "null" null_offset = it.offset_in_bytes;

            if it.name == "value" {
                inner_offset = it.offset_in_bytes;
                inner_info = it.type;
            }
        }
    }

    if inner_info.type == .ARRAY && (cast(*Type_Info_Array) inner_info).element_type != type_info(u8) {
        return .{}, "multi-dimensional array parameters are not supported";
    }

    elements: [..] u8;
    elements.allocator = temp;
    element_oid: Oid;
    has_nulls := false;

    for 0..count - 1 {
        at := view.data + it * element_info.runtime_size;
        if nullable && (cast(*bool) (at + null_offset)).* {
            has_nulls = true;
            put_u32(*elements, 0xffff_ffff);
            continue;
        }

        // The length is not known until the element is written, so it is filled in after.
        start := elements.count;

        put_u32(*elements, 0);

        oid, why := put_any_element(*elements, Any.{ inner_info, at + inner_offset });
        if why return .{}, why;

        element_oid = oid;
        patch_u32(*elements, start, cast(u32) (elements.count - start - 4));
    }

    if !element_oid {
        // An empty or all-null array still needs an element type.
        if inner_info.type == .ARRAY {
            element_oid = .BYTEA;
        } else {
            probe: [16] u8;
            scratch: [..] u8;
            scratch.allocator = temp;

            oid, why := put_any_element(*scratch, Any.{ inner_info, probe.data });
            if why return .{}, why;

            element_oid = oid;
        }
    }

    array_oid := array_oid_of(cast(u32) element_oid);
    if !array_oid return .{}, tprint("Postgres has no array type for % elements here", type_name(cast(u32) element_oid));

    out: [..] u8;
    out.allocator = temp;
    put_u32(*out, 1);
    put_u32(*out, xx has_nulls);
    put_u32(*out, cast(u32) element_oid);
    put_u32(*out, cast(u32) count);
    put_u32(*out, 1);
    put_bytes(*out, cast([] u8) elements);

    return .{ oid = array_oid, format = .BINARY, data = cast(string) out }, "";
}

// The binary form of one array element known only by its type information, and its OID: a
// byte string, a `Sql_Json(T)`, or one of PLAIN_TYPES.
put_any_element :: (out: *[..] u8, value: Any) -> Oid, string {
    info := value.type;

    if info.type == .ARRAY {
        put_bytes(out, any_array_view(value));
        return .BYTEA, "";
    }

    if is_json_info(info) {
        text, why := json_parameter_text(value);
        if why return cast(Oid) 0, why;

        put_u8(out, 1);
        put_bytes(out, text);

        return .JSONB, "";
    }

    oid, why, handled := any_put_scalar(out, value);
    if !handled return cast(Oid) 0, tprint("Postgres has no encoding for parameters of type %", type_to_string(info,, temp));

    return oid, why;
}

is_nullable :: ($T: Type) -> bool {
    return is_nullable_info(type_info(T));
}

is_nullable_info :: (info: *Type_Info) -> bool {
    if info.type != .STRUCT return false;
    return (cast(*Type_Info_Struct) info).polymorph_source_struct == type_info(Nullable);
}

// Whether `decode` of a `T` (or of a `Nullable(T)`) needs neither an allocator nor JSON options.
decodes_in_place :: ($T: Type) -> bool {
    #if #run is_nullable(T) {
        return decodes_in_place(type_of((cast(*T) null).value));
    } else {
        info := type_info(T);

        return T == bool || T == string || info.type == .INTEGER || info.type == .FLOAT;
    }
}

is_json :: ($T: Type) -> bool {
    return is_json_info(type_info(T));
}

is_json_info :: (info: *Type_Info) -> bool {
    if info.type != .STRUCT return false;
    return (cast(*Type_Info_Struct) info).polymorph_source_struct == type_info(Sql_Json);
}

// The document text of a `json` or `jsonb` value (or a text one holding JSON). Binary jsonb
// starts with a version byte, and 1 is the only version there is.
json_document :: (bytes: [] u8, format: Format, oid: u32) -> string, string {
    text := cast(string) bytes;

    if oid == xx Oid.JSONB && format == .BINARY {
        if !bytes.count return "", "an empty binary jsonb";
        if bytes[0] != 1 return "", tprint("jsonb version % is not supported", bytes[0]);
        return advance(text, 1), "";
    }

    if oid == xx Oid.JSONB || is_text_like(oid) return text, "";

    return "", tprint("% is not json", type_name(oid));
}

// The text of a `Sql_Json(T)` passed as `Any`, written by its `write` member.
json_parameter_text :: (value: Any) -> string, string {
    if value.type == type_info(Json_Raw) return (cast(*Json_Raw) value.value_pointer).text, "";

    s := cast(*Type_Info_Struct) value.type;
    value_offset, write_offset: s64 = -1;

    for s.members {
        if it.name == "value" value_offset = it.offset_in_bytes;
        if it.name == "write" write_offset = it.offset_in_bytes;
    }

    Writer :: #type (value: *void, builder: *String_Builder);
    write := (cast(*Writer) (value.value_pointer + write_offset)).*;

    if !write return "", "a Json value with no `write`: make it with Pg.json(value) or a declaration, not zeroed memory";

    builder: String_Builder;
    builder.allocator = temp;
    write(value.value_pointer + value_offset, *builder);

    return builder_to_string(*builder,, temp), "";
}

any_array_view :: (value: Any) -> [] u8 {
    array := cast(*Type_Info_Array) value.type;
    element := array.element_type.runtime_size;

    if array.array_type == .FIXED {
        return .{ array.array_count * element, value.value_pointer };
    }

    view := cast(*[] u8) value.value_pointer;

    return .{ view.count * element, view.data };
}

// An array of Jai enums as an array literal in text form, with no type, so the server reads it as
// the enum array the statement wants (binary arrays need the enum's OID, which only it knows).
encode_enum_array :: (value: Any) -> Param, string {
    array := cast(*Type_Info_Array) value.type;
    view := any_array_view(value);
    size := array.element_type.runtime_size;

    builder: String_Builder;
    builder.allocator = temp;
    append(*builder, "{");

    for 0..view.count / size - 1 {
        label, found := enum_value_label(Any.{ array.element_type, view.data + it * size });
        if !found return .{}, tprint("element % holds a value that is none of its enum's members", it + 1);

        if it append(*builder, ",");

        append_array_text(*builder, label);
    }

    append(*builder, "}");

    return .{ data = builder_to_string(*builder) }, "";
}

// An argument for an array parameter of another type than `text[]`.
encode_array_argument :: (value: Any) -> Param, string {
    if is_string_list(value.type) return encode_string_array(value);

    return encode_param(value);
}

// A list of strings (see `is_string_list`) as an array literal in text form, with no type, so the
// server reads the elements as the type the statement wants: a binary `text[]` is only ever text.
encode_string_array :: (value: Any) -> Param, string {
    if is_nullable_info(value.type) {
        members := (cast(*Type_Info_Struct) value.type).members;
        list: Any;

        for members {
            at := value.value_pointer + it.offset_in_bytes;

            if it.name == "null" && (cast(*bool) at).* return .{ null = true }, "";
            if it.name == "value" list = .{ it.type, at };
        }

        return encode_string_array(list);
    }

    view := any_array_view(value);
    element := (cast(*Type_Info_Array) value.type).element_type;
    builder: String_Builder;
    builder.allocator = temp;

    append(*builder, "{");

    for 0..view.count / element.runtime_size - 1 {
        at := view.data + it * element.runtime_size;

        if it append(*builder, ",");

        text: string;

        if is_nullable_info(element) {
            item := (cast(*Nullable(string)) at).*;

            if item.null {
                append(*builder, "NULL");
                continue;
            }

            text = item.value;
        } else {
            text = (cast(*string) at).*;
        }

        if contains_zero(text) return .{}, "a string parameter holds a zero byte, which Postgres text cannot store";

        append_array_text(*builder, text);
    }

    append(*builder, "}");

    return .{ data = builder_to_string(*builder) }, "";
}

// One element of an array literal, quoted.
append_array_text :: (builder: *String_Builder, text: string) {
    append(builder, "\"");

    for text {
        if it == #char "\"" || it == #char "\\" append(builder, "\\");
        append(builder, it);
    }

    append(builder, "\"");
}

// The labels of an enum's members, in declaration order.
enum_labels :: (info: *Type_Info) -> [] string {
    names := (cast(*Type_Info_Enum) info).names;
    labels := NewArray(names.count, string,, temp);

    for names labels[it_index] = enum_label(it);

    return labels;
}

// The label of a Jai enum value, as a Postgres enum spells it.
enum_value_label :: (value: Any) -> string, bool {
    info := cast(*Type_Info_Enum) value.type;
    number := any_integer(value);

    for info.values if it == number return enum_label(info.names[it_index]), true;

    return "", false;
}

any_integer :: (value: Any) -> s64 {
    info := value.type;
    if info.type == .ENUM info = (cast(*Type_Info_Enum) info).internal_type;

    integer := cast(*Type_Info_Integer) info;
    data := value.value_pointer;

    if info.runtime_size == {
        case 1; return ifx integer.signed then (cast(*s8) data).* else (cast(*u8) data).*;
        case 2; return ifx integer.signed then (cast(*s16) data).* else (cast(*u16) data).*;
        case 4; return ifx integer.signed then (cast(*s32) data).* else (cast(*u32) data).*;
    }

    return (cast(*s64) data).*;
}
