// Releases strings and optional pointers owned by a typed row; resets decoded fields. Not for a
// row read with `Csv_Options.borrow`: use the reader form below. A [Csv_Record] from [copy] is
// released too, including its field strings; never pass the borrowed fields of [next].
//
// ```jai
// owned := copy(string.["x", "y"]);
// free_csv(*owned);
// assert(owned.fields.count == 0);
//
// User :: struct {
//     name: string;
// }
//
// r := csv_reader(User, cast([] u8) "ada\n");
// defer free(*r);
// user, present, _ := next(*r);
// assert(present && user.name == "ada");
// free_csv(*user);
// assert(user.name == "");
// ```
free_csv :: (value: *$T) {
    #if T == Csv_Record {
        free_strings(value.fields);
        value.* = .{};
    } else {
        #insert -> string {
            return generate_csv(T, .FREE);
        };
    }
}

// Releases a row of `reader` the way its options allow: with `borrow` the optional pointers and the
// strings that are copies, not the strings that are slices of the input; otherwise as free_csv(*row). Use it
// in code that does not know how the reader was opened.
//
// ```jai
// User :: struct {
//     name: string;
// }
//
// r := csv_reader(User, cast([] u8) "ada\n", .{ borrow = true });
// defer free(*r);
// user, present, _ := next(*r);
// assert(present && user.name == "ada");
// free_csv(*r, *user);
// ```
free_csv :: (reader: *Csv_Reader($Row), value: *Row) {
    if reader.options.borrow {
        #insert -> string {
            return generate_csv(Row, .FREE_BORROWED);
        };
    } else free_csv(value);
}

// Writes a header record and then one record per element of `rows`, honoring `@Csv(name="...")`
// and `@Csv(skip)`. Fails like [write_csv]; records before the failing one stay written.
//
// ```jai
// User :: struct {
//     name: string;
//     age: int;
// }
//
// builder: String_Builder;
// users := User.[.{ "ada", 36 }];
// error := write_csv(*builder, users, .{ line_ending = .LF });
// assert(error.kind == .NONE);
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "name,age\nada,36\n");
// ```
write_csv :: (out: *String_Builder, rows: [] $T, options := Csv_Options.{}) -> Csv_Error {
    fields: [..] string;

    defer array_free(fields);

    #insert -> string {
        return generate_csv(T, .HEADER);
    };

    error := write_csv(out, fields, options);
    if error.kind != .NONE return error;

    for value: rows {
        fields.count = 0;

        {
            #insert -> string {
                return generate_csv(T, .ENCODE);
            };

            defer {
                #insert -> string {
                    return generate_csv(T, .CLEAN);
                };
            }

            error = write_csv(out, fields, options);
        }

        if error.kind != .NONE return error;
    }

    return .{};
}

// Writes `rows` as a CSV document, a header record and then one record per element, and returns
// it as text from `context.allocator`; free it with `free`. See [write_csv] for the options and
// failures.
//
// ```jai
// User :: struct {
//     name: string;
//     age: int;
// }
//
// text, error := to_csv(User.[.{ "ada", 36 }], .{ line_ending = .LF });
// assert(error.kind == .NONE && text == "name,age\nada,36\n");
// free(text);
// ```
to_csv :: (rows: [] $T, options := Csv_Options.{}) -> string, Csv_Error {
    builder: String_Builder;

    error := write_csv(*builder, rows, options);

    if error.kind != .NONE {
        free_buffers(*builder);

        return "", error;
    }

    return builder_to_string(*builder), .{};
}

#scope_module
decode_row :: (r: *Csv_Core, fields: [] string, value: *$T) -> bool {
    #insert -> string {
        return generate_csv(T, .DECODE);
    };
}

locate_error :: (r: *Csv_Core, index: int) {
    offset := r.record_offset;
    line := r.record_line;
    line_start := r.record_line_start;

    if index >= 0 && index < r.fields.count {
        if r.record_scanned {
            offset, line, line_start = field_position(r, index);
        } else {
            cell := r.cells[index];
            offset = cell.offset;
            line = cell.line;
            line_start = cell.line_start;
        }
    }

    r.error.offset = offset;
    r.error.line = line;
    r.error.column = offset - line_start + 1;
}

// Finds the document column of each member of `Row`, once per reader: by header name, or by
// declaration order without a header. A member the header lacks gets -1, which decoding reports.
bind_columns :: (r: *Csv_Reader($Row)) {
    #insert -> string {
        return generate_csv(Row, .BIND);
    };

    r.bound = true;
}

member_column :: (r: *Csv_Core, name: string, order: int) -> int {
    if !r.options.header return order;

    return Hash_Map.get(*r.header_index, name, -1);
}

read_cell :: (r: *Csv_Core, text: string, out: *$T, name: string) -> bool {
    #if type_info(T).type == .POINTER {
        if !text.count {
            out.* = null;
            return true;
        }

        out.* = New(type_of(out.*.*));

        return read_cell(r, text, out.*, name);
    } else #if T == string {
        // With `borrow` the input is a slice and outlives the row; text read through the buffer
        // (doubled quotes) is outside it and is copied.
        if r.options.borrow && slice_of_input(r, text) out.* = text;
        else out.* = copy_string(text);

        return true;
    } else #if T == bool {
        if text == "true" {
            out.* = true;
            return true;
        }

        if text == "false" {
            out.* = false;
            return true;
        }
    } else #if type_info(T).type == .INTEGER {
        number, ok := parse_integer(text, T);
        if ok {
            out.* = number;
            return true;
        }
    } else #if type_info(T).type == .FLOAT {
        number, ok := parse_float(text, T);
        if ok {
            out.* = number;
            return true;
        }
    }

    fail(r, .TYPE, "invalid or empty typed column");
    r.error.column_name = name;

    return false;
}

// Reads `text` as a whole decimal number of type `T`, with the result of `string_to_int(text, 10, T)`
// and no text left over. Plain digits with an optional sign (up to 18, so the value cannot overflow
// 64 bits and needs no check per digit) are read here from the bytes; anything else, such as
// white space, a number out of range or a sign on an unsigned type, goes to `string_to_int`.
parse_integer :: (text: string, $T: Type) -> T, bool {
    data := text.data;
    count := text.count;
    at := 0;
    negative := false;

    if count > 0 && (data[0] == #char "-" || data[0] == #char "+") {
        negative = data[0] == #char "-";
        at = 1;
    }

    if count - at >= 1 && count - at <= 18 {
        value: u64;

        while at < count {
            digit := cast(u64) data[at] - 48;
            if digit > 9 break;

            value = value * 10 + digit;
            at += 1;
        }

        if at == count {
            info := cast(*Type_Info_Integer) type_info(T);
            limit: u64 = 0xffffffffffffffff;
            bits := size_of(T) * 8;

            if bits < 64 limit = ((cast(u64) 1) << cast(u64) bits) - 1;
            if info.signed limit >>= 1;

            if !negative && value <= limit return cast,trunc(T) value, true;
            if negative && info.signed && value <= limit + 1 return cast,trunc(T) (0 - value), true;
        }
    }

    number, ok, rest := string_to_int(text, 10, T);

    return number, ok && !rest.count;
}

// The powers of ten a `float64` holds exactly.
EXACT_POWERS :: float64.[1, 1.0e1, 1.0e2, 1.0e3, 1.0e4, 1.0e5, 1.0e6, 1.0e7, 1.0e8, 1.0e9, 1.0e10, 1.0e11, 1.0e12, 1.0e13, 1.0e14, 1.0e15, 1.0e16, 1.0e17, 1.0e18, 1.0e19, 1.0e20, 1.0e21, 1.0e22];

// Reads `text` as a whole number of type `T`, with the result of `string_to_float64` (`string_to_float`
// for `float32`) and no text left over. A short plain decimal (`12`, `-3.14159`) has an exact integer
// mantissa and an exact power of ten, so one division rounds it correctly: that is read here from the
// bytes. Anything else (an exponent, a long mantissa, a missing digit, white space, `inf`) goes to the
// general reader.
parse_float :: (text: string, $T: Type) -> T, bool {
    data := text.data;
    count := text.count;
    at := 0;
    negative := false;

    if count > 0 && (data[0] == #char "-" || data[0] == #char "+") {
        negative = data[0] == #char "-";
        at = 1;
    }

    // `float32` holds integers to 2^24 and powers of ten to 10^10 exactly; `float64` to 2^53 and 10^22.
    max_digits := ifx T == float32 then 7 else 15;
    max_fraction := ifx T == float32 then 10 else 22;

    mantissa: u64;
    whole := 0;
    fraction := 0;

    while at < count {
        digit := cast(u64) data[at] - 48;
        if digit > 9 break;

        mantissa = mantissa * 10 + digit;
        whole += 1;
        at += 1;

        if whole > max_digits break;
    }

    if whole >= 1 && whole <= max_digits && at < count && data[at] == #char "." {
        at += 1;

        while at < count {
            digit := cast(u64) data[at] - 48;
            if digit > 9 break;

            mantissa = mantissa * 10 + digit;
            fraction += 1;
            at += 1;

            if whole + fraction > max_digits break;
        }

        if fraction == 0 whole = 0;
    }

    if at == count && whole >= 1 && whole + fraction <= max_digits && fraction <= max_fraction {
        number: T;

        #if T == float32 number = cast(float32) mantissa / cast(float32) EXACT_POWERS[fraction];
        else number = cast(float64) mantissa / EXACT_POWERS[fraction];

        return ifx negative then -number else number, true;
    }

    number: T;
    ok: bool;
    rest: string;

    #if T == float32 number, ok, rest = string_to_float(text);
    else number, ok, rest = string_to_float64(text);

    return number, ok && !rest.count;
}

// Whether `text` is a part of the reader's input, which a borrowing row does not own.
slice_of_input :: (r: *Csv_Core, text: string) -> bool {
    return text.data >= r.input.data && text.data < r.input.data + r.input.count;
}

free_cell :: (value: *$T) {
    #if type_info(T).type == .POINTER {
        if value.* {
            free_cell(value.*);
            free(value.*);
            value.* = null;
        }
    } else #if T == string {
        if value.data free(value.data);
        value.* = "";
    }
}

// Releases an optional pointer but not what it points at, which a borrowing row does not own.
free_pointer :: (value: *$T) {
    if value.* {
        free(value.*);
        value.* = null;
    }
}

write_cell :: (value: $T) -> string {
    #if type_info(T).type == .POINTER {
        if !value return "";
        return write_cell(value.*);
    } else #if T == string {
        return value;
    } else #if type_info(T).type == .FLOAT {
        return sprint("%", formatFloat(value, mode = .SHORTEST));
    } else return sprint("%", value);
}
