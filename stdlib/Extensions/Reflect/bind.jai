// Arguments into a note struct, by its type information. The struct's own notes say what its
// fields take: see the module's first comment.

#scope_module

// The notes on a field of a note struct.
Field_Rules :: struct {
    required: bool;
    positional: bool;
    range: Range_Rule;
    one_of: [] Literal;
    alias: [] string;
    excludes: [] string;
    needs: [] string;
    example: Literal;
}

Range_Rule :: struct {
    low: Number; @Required @Positional
    high: Number; @Required @Positional
}

// The notes on a note struct.
Struct_Rules :: struct {
    note: Note_Rule;
    on: Note_Targets;
    repeatable: bool;
}

Note_Rule :: struct {
    name: string; @Required @Positional
}

// A field of a note struct with its rules.
Field :: struct {
    name: string;
    info: *Type_Info;
    offset: s64;
    rules: Field_Rules;
    nested: Schema; // of a struct field, where `constant_schema` built it
    set: bool;
}

// The fields of `info`, each with its rules. A `using` member's fields count as the struct's own.
// `problems` gets what is wrong with the struct as a note.
note_fields :: (info: *Type_Info_Struct, problems: *[..] string, fields: *[..] Field, offset := 0) {
    for *member: info.members {
        if member.flags & .CONSTANT continue;

        if (member.flags & .USING) && member.type.type == .STRUCT {
            note_fields(cast(*Type_Info_Struct) member.type, problems, fields, offset + member.offset_in_bytes);
            continue;
        }

        field := Field.{ name = member.name, info = member.type, offset = offset + member.offset_in_bytes };

        if member.notes.count field.rules = rules_of(member.notes, Field_Rules, problems,, temp);

        if !supported(field.info) {
            array_add(problems, tprint("`%.%`: a note field is a bool, a number, a string, an enum, a struct of these, or a `[] T` of them, not %", info.name, field.name, type_to_string(field.info,, temp)));
            continue;
        }

        for fields.* {
            if same_field(it, field.name) {
                array_add(problems, tprint("`%.%` and `%.%` are the same name in a note", info.name, it.name, info.name, field.name));
            }

            for alias: field.rules.alias if same_field(it, alias) {
                array_add(problems, tprint("`%.%`: the alias `%` is also `%`", info.name, field.name, alias, it.name));
            }
        }

        array_add(fields, field);
    }
}

// What must hold between the fields once all are known: where positional values can go, and that
// a bare word can mean only one thing.
check_positionals :: (info: *Type_Info_Struct, fields: [] Field, problems: *[..] string) {
    list := "";

    for fields {
        if !it.rules.positional continue;

        if list array_add(problems, tprint("`%.%`: a positional list takes every value left, so `%` cannot be positional", info.name, it.name, it.name));
        if is_list(it.info) list = it.name;

        element := ifx is_list(it.info) then list_element(it.info) else it.info;

        if element.type != .ENUM continue;

        for value: (cast(*Type_Info_Enum) element).names {
            for flag: fields if flag.info.type == .BOOL && same_field(flag, value) {
                array_add(problems, tprint("`%`: the word `%` is both the flag `%` and a value of the positional `%`", info.name, value, flag.name, it.name));
            }
        }
    }
}

// Reads `notes` as one note per field of `Rules`, each note named after its field.
rules_of :: (notes: [] string, $Rules: Type, problems: *[..] string) -> Rules {
    rules: Rules;
    info := cast(*Type_Info_Struct) type_info(Rules);

    for note: notes {
        head := note_head(note);

        for *member: info.members {
            if !same_name(head, member.name) continue;

            taken, problem := parse_note(note,, temp);

            if problem {
                array_add(problems, tprint("`@%`: %", note, problem));
                break;
            }

            argument := Argument.{ form = .CALL, name = member.name, arguments = taken.arguments };

            if member.type.type == .BOOL && !taken.arguments.count argument = .{ form = .VALUE, value = member.name };

            // `@Example("x")` gives the one value of a field that takes one.
            single := !is_list(member.type) && !is_flags(member.type) && !is_nested(member.type);

            if single && taken.arguments.count == 1 && taken.arguments[0].form == .VALUE {
                argument = .{ form = .NAMED, name = member.name, value = taken.arguments[0].value };
            }

            bound: [..] Problem;
            bound.allocator = temp;
            bind_arguments(info, schema_of(info), cast(*u8) *rules, .[argument], *bound);

            for bound array_add(problems, tprint("`@%`: %", note, it.message));

            break;
        }
    }

    return rules;
}

// What a note struct accepts: its fields with their rules, and what is wrong with the struct itself.
Schema :: struct {
    fields: [] Field;
    problems: [] string;
}

// Reading the rules means reading the notes of every field, so a note type's are built once, as a
// constant: see `constant_schema`.
schema_of :: (info: *Type_Info_Struct) -> Schema {
    problems: [..] string;
    problems.allocator = temp;
    fields: [..] Field;
    fields.allocator = temp;
    note_fields(info, *problems, *fields);

    if !problems.count check_positionals(info, fields, *problems);

    return .{ fields, problems };
}

// `schema_of` with the schema of each struct field in it. One level only: reading a field's rules
// takes a schema itself, and building every level would not end. Deeper ones are built per read.
constant_schema :: (info: *Type_Info_Struct) -> Schema {
    schema := schema_of(info);

    for *schema.fields if is_nested(it.info) it.nested = schema_of(cast(*Type_Info_Struct) it.info);

    return schema;
}

// Sets the fields of the struct at `target`, described by `info`, from `arguments`. Returns the
// names of the fields that were given. Strings with escapes and lists are allocated with
// `context.allocator`.
bind_arguments :: (info: *Type_Info_Struct, schema: Schema, target: *u8, arguments: [] Argument, problems: *[..] Problem) -> given: [..] string {
    given: [..] string;

    if schema.problems.count {
        for schema.problems add_problem(problems, "", "%", it);

        return given;
    }

    // A copy, to mark which are set.
    fields := array_copy(schema.fields,, temp);

    named := false;
    position := 0;

    for argument: arguments {
        if argument.form == .VALUE {
            bind_value(fields, argument.value, target, *position, named, problems);
        } else {
            named = true;
            bind_named(fields, argument, target, problems);
        }
    }

    for *fields {
        if !it.set {
            if it.rules.required {
                if it.rules.positional add_problem(problems, it.name, "`%` is missing%", it.name, hint(it));
                else add_problem(problems, it.name, "`%` is missing, write `%=%`", it.name, it.name, example_of(it));
            }

            continue;
        }

        array_add(*given, it.name);

        for other: it.rules.excludes for target_field : fields if target_field.set && same_field(target_field, other) {
            add_problem(problems, it.name, "`%` cannot be given with `%`", it.name, target_field.name);
        }

        for other: it.rules.needs for target_field : fields if !target_field.set && same_field(target_field, other) {
            add_problem(problems, it.name, "`%` needs `%`", it.name, target_field.name);
        }
    }

    return given;
}

is_list :: (info: *Type_Info) -> bool {
    return info.type == .ARRAY;
}

is_flags :: (info: *Type_Info) -> bool {
    return info.type == .ENUM && ((cast(*Type_Info_Enum) info).enum_type_flags & .FLAGS) != 0;
}

// A struct written as `name(arguments)`; `Number` and `Literal` are single values.
is_nested :: (info: *Type_Info) -> bool {
    return info.type == .STRUCT && info != type_info(Number) && info != type_info(Literal);
}

#scope_file

// A value without a name: a flag, or the next positional field.
bind_value :: (fields: [] Field, value: string, target: *u8, position: *int, named: bool, problems: *[..] Problem) {
    field: *Field;

    // A bare word that names a flag sets it.
    if value[0] != #char "\"" {
        for *fields if it.info.type == .BOOL && field_named(it, value) field = it;
    }

    if field {
        if mark_set(field, problems) write_bool(target + field.offset, true);

        return;
    }

    while position.* < fields.count && !fields[position.*].rules.positional position.* += 1;

    if position.* >= fields.count {
        unknown_value(fields, value, problems);

        return;
    }

    field = *fields[position.*];

    if named {
        add_problem(problems, field.name, "`%`: a value without a name cannot follow a named argument", value);
    } else if is_list(field.info) {
        // A positional list takes every value left, in place of the field's default.
        if !field.set {
            (cast(*Array_View_64) (target + field.offset)).* = .{};
            field.set = true;
        }

        append_element(field, target, value, problems);
    } else {
        if mark_set(field, problems) set_value(field, target + field.offset, value, problems);

        position.* += 1;
    }
}

// `name=value` or `name(arguments)`.
bind_named :: (fields: [] Field, argument: Argument, target: *u8, problems: *[..] Problem) {
    field: *Field;

    for *fields if field_named(it, argument.name) field = it;

    if !field {
        unknown_field(fields, argument.name, problems);

        return;
    }

    if !mark_set(field, problems) return;

    at := target + field.offset;
    name := field.name;

    if argument.form == .NAMED {
        if is_list(field.info) || is_flags(field.info) {
            add_problem(problems, name, "`%` is a list, write `%(%)`", name, name, argument.value);
        } else if is_nested(field.info) {
            add_problem(problems, name, "`%` is a struct, write `%(%)`", name, name, argument.value);
        } else {
            set_value(field, at, argument.value, problems);
        }
    } else if is_list(field.info) {
        write_list(field, at, argument.arguments, problems);
    } else if is_flags(field.info) {
        write_flags(cast(*Type_Info_Enum) field.info, at, argument.arguments, name, problems);
    } else if is_nested(field.info) {
        inner: [..] Problem;
        inner.allocator = temp;
        nested := cast(*Type_Info_Struct) field.info;

        // Which of the nested fields were given is not part of the reading.
        schema := field.nested;

        if !schema.fields.count schema = schema_of(nested);

        nested_given := bind_arguments(nested, schema, at, argument.arguments, *inner);

        array_free(nested_given);

        for inner {
            add_problem(problems, name, "in `%(...)`: %", name, it.message);
            free(it.message);
        }
    } else {
        add_problem(problems, name, "`%` takes one value, write `%=%`", name, name, example_of(field));
    }
}

list_element :: (info: *Type_Info) -> *Type_Info {
    return (cast(*Type_Info_Array) info).element_type;
}

supported :: (info: *Type_Info) -> bool {
    if info.type == {
        case .BOOL; return true;
        case .INTEGER; return info.runtime_size <= 8; // wider than a value is read
        case .FLOAT; return true;
        case .STRING; return true;
        case .ENUM; return true;
        case .STRUCT; return true;
        case .ARRAY;
            array := cast(*Type_Info_Array) info;

            if array.array_type != .VIEW return false;

            element := array.element_type;

            return element.type == .STRING || element.type == .INTEGER || element.type == .FLOAT || element.type == .BOOL || element.type == .ENUM || (element.type == .STRUCT && !is_nested(element));
        case; return false;
    }
}

same_field :: (field: Field, name: string) -> bool {
    return same_name(field.name, name);
}

// Whether `name` names the field, by its own name or an alias.
field_named :: (field: *Field, name: string) -> bool {
    if same_name(field.name, name) return true;

    for field.rules.alias if same_name(it, name) return true;

    return false;
}

mark_set :: (field: *Field, problems: *[..] Problem) -> bool {
    if field.set {
        add_problem(problems, field.name, "`%` is given twice", field.name);

        return false;
    }

    field.set = true;

    return true;
}

// An example of the field's value, as its message shows it.
example_of :: (field: *Field) -> string {
    info := ifx is_list(field.info) then list_element(field.info) else field.info;
    example := field.rules.example.text;

    if !example && info.type == .ENUM example = (cast(*Type_Info_Enum) info).names[0];
    if !example && field.rules.range.high.text example = field.rules.range.low.text;
    if !example example = "…";
    if info.type == .STRING return tprint("\"%\"", example);

    return example;
}

hint :: (field: *Field) -> string {
    if !field.rules.example.text return "";

    return tprint(", as in `%`", example_of(field));
}

unknown_value :: (fields: [] Field, value: string, problems: *[..] Problem) {
    // A bare word that names a field which is no flag lacks its value.
    for *field: fields if value[0] != #char "\"" && field_named(field, value) {
        if is_list(field.info) || is_nested(field.info) || is_flags(field.info) {
            add_problem(problems, field.name, "`%` needs its values, write `%(%)`", field.name, field.name, example_of(field));
        } else {
            add_problem(problems, field.name, "`%` needs a value, write `%=%`", field.name, field.name, example_of(field));
        }

        return;
    }

    unknown_field(fields, value, problems);
}

unknown_field :: (fields: [] Field, name: string, problems: *[..] Problem) {
    names: [..] string;
    names.allocator = temp;

    for fields array_add(*names, it.name);

    closest := suggest(name, names);

    if closest {
        add_problem(problems, "", "unknown field `%`, did you mean `%`?", name, closest);
    } else if fields.count {
        add_problem(problems, "", "unknown field `%`; the fields are %", name, join(..names, ", ",, temp));
    } else {
        add_problem(problems, "", "unknown field `%`; this note takes no arguments", name);
    }
}

// Writes a value into `field`, then checks it against the field's `@Range` and `@OneOf`.
set_value :: (field: *Field, at: *u8, text: string, problems: *[..] Problem) {
    set_element(field, field.info, at, text, problems);
}

set_element :: (field: *Field, info: *Type_Info, at: *u8, text: string, problems: *[..] Problem) {
    before := problems.count;

    write_value(info, at, text, field.name, problems);

    if problems.count != before return;

    written := text;

    if text[0] == #char "\"" written, _ = unquote(text,, temp);

    range := field.rules.range;

    if range.low.text {
        value, ok := parse_float(written);
        low, _ := parse_float(range.low.text);
        high, _ := parse_float(range.high.text);

        if ok && (value < low || value > high) {
            add_problem(problems, field.name, "`%` is % to %, not `%`", field.name, range.low.text, range.high.text, written);
        }
    }

    if !field.rules.one_of.count return;

    number, is_number := parse_float(written);
    allowed: [..] string;
    allowed.allocator = temp;

    for field.rules.one_of {
        if it.text == written return;

        other, ok := parse_float(it.text);

        if ok && is_number && other <= number && other >= number return; // the same number, written another way

        array_add(*allowed, it.text);
    }

    add_problem(problems, field.name, "`%` is one of %, not `%`", field.name, join(..allowed, ", ",, temp), written);
}

// Appends one value to the positional list `field`.
append_element :: (field: *Field, target: *u8, value: string, problems: *[..] Problem) {
    element := list_element(field.info);
    view := cast(*Array_View_64) (target + field.offset);
    size := element.runtime_size;
    data := cast(*u8) alloc((view.count + 1) * size);

    memcpy(data, view.data, view.count * size);
    memset(data + view.count * size, 0, size);
    set_element(field, element, data + view.count * size, value, problems);

    free(view.data); // this procedure's, from the value before
    view.data = data;
    view.count += 1;
}

write_list :: (field: *Field, at: *u8, arguments: [] Argument, problems: *[..] Problem) {
    element := list_element(field.info);
    size := element.runtime_size;
    view := cast(*Array_View_64) at;

    view.count = 0;
    view.data = null;

    if !arguments.count return;

    data := cast(*u8) alloc(arguments.count * size);

    memset(data, 0, arguments.count * size);

    for arguments {
        if it.form != .VALUE {
            add_problem(problems, field.name, "`%(...)` takes values, not `%`", field.name, it.name);
            continue;
        }

        set_element(field, element, data + it_index * size, it.value, problems);
    }

    view.data = data;
    view.count = arguments.count;
}

write_flags :: (info: *Type_Info_Enum, at: *u8, arguments: [] Argument, field: string, problems: *[..] Problem) {
    bits: s64;

    for arguments {
        if it.form != .VALUE {
            add_problem(problems, field, "`%(...)` takes values, not `%`", field, it.name);
            continue;
        }

        index := enum_index(info, it.value, field, problems);

        if index >= 0 bits |= info.values[index];
    }

    write_integer(at, info.runtime_size, bits);
}

enum_index :: (info: *Type_Info_Enum, word: string, field: string, problems: *[..] Problem) -> int {
    for info.names if it == word return it_index;

    if word.count && word[0] == #char "." {
        add_problem(problems, field, "`%` is written without the dot, as `%`", word, slice(word, 1, word.count - 1));

        return -1;
    }

    closest := suggest(word, info.names);

    if closest {
        add_problem(problems, field, "unknown value `%` for `%`, did you mean `%`?", word, field, closest);
    } else {
        add_problem(problems, field, "unknown value `%` for `%`; the values are %", word, field, join(..info.names, ", ",, temp));
    }

    return -1;
}

write_bool :: (at: *u8, value: bool) {
    (cast(*bool) at).* = value;
}

// A store of the field's own width, so the bytes are in the target's order.
write_integer :: (at: *u8, size: s64, value: s64) {
    if size == {
        case 1; at.* = cast,no_check(u8) value;
        case 2; (cast(*u16) at).* = cast,no_check(u16) value;
        case 4; (cast(*u32) at).* = cast,no_check(u32) value;
        case 8; (cast(*s64) at).* = value;
    }
}

// Reads `text`, as written, into the value of type `info` at `at`.
write_value :: (info: *Type_Info, at: *u8, text: string, field: string, problems: *[..] Problem) {
    quoted := text[0] == #char "\"";

    if info.type == .STRING {
        if !quoted {
            add_problem(problems, field, "`%` is a string, write `\"%\"`", field, text);

            return;
        }

        decoded, problem := unquote(text);

        if problem add_problem(problems, field, "`%` in `%`: %", field, text, problem);

        (cast(*string) at).* = decoded;

        return;
    }

    if info == type_info(Literal) {
        value := text;

        if quoted {
            decoded, problem := unquote(text);

            if problem add_problem(problems, field, "`%` in `%`: %", field, text, problem);

            value = decoded;
        }

        (cast(*Literal) at).* = .{ value };

        return;
    }

    if quoted {
        add_problem(problems, field, "`%` is not a string, write it without quotes", field);

        return;
    }

    if info == type_info(Number) {
        _, ok := parse_integer(text);

        if !ok _, ok = parse_float(text);

        if !ok add_problem(problems, field, "`%` takes a number, not `%`", field, text);
        else {
            (cast(*Number) at).* = .{ text };
        }

        return;
    }

    if info.type == {
        case .BOOL;
            if text == "true" then write_bool(at, true);
            else if text == "false" then write_bool(at, false);
            else add_problem(problems, field, "`%` is `true` or `false`, not `%`", field, text);
        case .INTEGER;
            integer := cast(*Type_Info_Integer) info;
            value, ok := parse_integer(text);

            if !ok {
                add_problem(problems, field, "`%` takes a whole number, not `%`", field, text);

                return;
            }

            bits := info.runtime_size * 8;
            fits: bool;

            if value.negative {
                fits = integer.signed && value.magnitude <= ((cast(u64) 1) << (bits - 1));
            } else if integer.signed {
                fits = value.magnitude < ((cast(u64) 1) << (bits - 1));
            } else {
                fits = bits == 64 || value.magnitude < ((cast(u64) 1) << bits);
            }

            if !fits || value.overflow {
                add_problem(problems, field, "`%` does not fit `%`, a %-bit % integer", text, field, bits, ifx integer.signed then "signed" else "unsigned");

                return;
            }

            write_integer(at, info.runtime_size, cast,no_check(s64) (ifx value.negative then 0 - value.magnitude else value.magnitude));
        case .FLOAT;
            value, ok := parse_float(text);

            if !ok add_problem(problems, field, "`%` takes a number, not `%`", field, text);
            else if info.runtime_size == 4 then (cast(*float32) at).* = cast(float32) value;
            else (cast(*float64) at).* = value;
        case .ENUM;
            enum_info := cast(*Type_Info_Enum) info;
            index := enum_index(enum_info, text, field, problems);

            if index >= 0 write_integer(at, info.runtime_size, enum_info.values[index]);
        case .STRUCT;
            add_problem(problems, field, "`%` is a struct, write `%(...)`", field, field);
        case; // `supported` lets no other type through.
    }
}
