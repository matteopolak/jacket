// Compile-time half of Args: reads a struct's fields and notes, rejects bad declarations with
// a message naming the field, and writes the Jai source of the parser (an `#insert` in
// parse_command), of the help description (describe) and of the Help and Is_Set structs.
//
// Everything here runs inside the compiler. Nothing here is called at run time.

#scope_module

Field_Kind :: enum u8 {
    FLAG;
    COUNT;
    INT;
    FLOAT;
    STRING;
    ENUM;
    LIST;
    SUBCOMMAND;
    SELECTOR;
    INVALID;
}

Field :: struct {
    name: string;
    info: *Type_Info;
    kind: Field_Kind;
    element: *Type_Info; // LIST
    element_kind: Field_Kind;
    long: string;
    short: u8;
    env: string;
    value_name: string;
    has_range: bool;
    range_lo: string;
    range_hi: string;
    positional: bool;
    required: bool;
    hidden: bool;
    global: bool;
    optional: bool;
    conflicts: [..] string;
    requires: [..] string;
}

Analysis :: struct {
    type_name: string;
    declared: Source_Code_Location; // of the struct, where complaints are reported
    ok := true;
    quiet: bool;
    fields: [..] Field;
}

// Names the Help struct reserves for itself.
help_meta_field :: (name: string) -> bool {
    return name == "about" || name == "version";
}

complain :: (analysis: *Analysis, field: string, message: string) {
    analysis.ok = false;
    if analysis.quiet return;
    where := ifx field.count then tprint("%.%", analysis.type_name, field) else analysis.type_name;
    compiler_report(tprint("Args: %: %", where, message), analysis.declared);
}

// What the `@Arg(...)` note of a field takes.
Arg :: struct {
    positional: bool;
    required: bool;
    count: bool;
    hidden: bool;
    global: bool;
    optional: bool;
    subcommand: bool;
    short: string; @Example("c")
    long: string; @Example("output-file")
    env: string; @Example("MY_TOOL_JOBS")
    value: string; @Example("FILE")
    range: Arg_Range;
    conflicts: [] string; @Example("other_field")
    requires: [] string; @Example("other_field")
}

Arg_Range :: struct {
    low: Reflect.Number; @Required @Positional
    high: Reflect.Number; @Required @Positional
}

// The note of `member`, in temporary storage. Its problems are reported by `read_field`.
arg_note :: (member: *Type_Info_Struct_Member) -> Reflect.Reading(Arg) {
    return Reflect.read_note(member.notes, Arg,, temp);
}

// Complains about a note written as one of `Arg`'s fields, such as `@short=c`, and shows how the
// `@Arg` note says it. Only the exact spellings that were once notes of their own: a flag alone,
// `name=value`, or `range(...)`. Any other note is another module's.
check_bare_note :: (analysis: *Analysis, field: string, note: string) {
    end := 0;
    while end < note.count && note[end] != #char "=" && note[end] != #char "(" end += 1;

    head := slice(note, 0, end);
    info := cast(*Type_Info_Struct) type_info(Arg);

    for info.members {
        if head != it.name continue;

        written := it.name;

        if it.type == type_info(bool) {
            if end < note.count continue;
        } else {
            if end == note.count continue;

            rest := slice(note, end + 1, note.count - end - 1);

            if it.type == type_info(Arg_Range) {
                if note[end] != #char "(" continue;
                written = tprint("%(%", it.name, rest);
            } else {
                if note[end] != #char "=" continue;

                if it.type == type_info([] string) written = tprint("%(\"%\")", it.name, rest);
                else written = tprint("%=\"%\"", it.name, rest);
            }
        }

        complain(analysis, field, tprint("`@%` is written `@Arg(%)`", note, written));

        return;
    }
}

classify_scalar :: (info: *Type_Info) -> Field_Kind {
    if info.type == {
        case .BOOL; return .FLAG;
        case .INTEGER; return .INT;
        case .FLOAT; return .FLOAT;
        case .STRING; return .STRING;
        case .ENUM;
            enum_info := cast(*Type_Info_Enum) info;
            if enum_info.enum_type_flags & .FLAGS return .INVALID;

            return .ENUM;
        case; return .INVALID;
    }
}

// Reads one field: its type, then its notes.
read_field :: (analysis: *Analysis, member: *Type_Info_Struct_Member) -> Field {
    field: Field;
    field.name = member.name;
    field.info = member.type;
    field.long = kebab(member.name);
    name := member.name;

    reading := arg_note(member);
    is_subcommand := reading.value.subcommand;
    info := member.type;

    if info.type == .ARRAY {
        array := cast(*Type_Info_Array) info;
        if array.array_type != .RESIZABLE {
            complain(analysis, name, "arrays other than `[..] T` are not supported; use a resizable array for a repeatable option");
            field.kind = .INVALID;
        } else {
            field.element = array.element_type;
            field.element_kind = classify_scalar(array.element_type);
            if field.element_kind == .INVALID || field.element_kind == .FLAG {
                complain(analysis, name, tprint("a list of % is not supported; the elements can be integers, floats, strings or enums", type_label(array.element_type)));
                field.kind = .INVALID;
            } else {
                field.kind = .LIST;
            }
        }
    } else if info.type == .STRUCT {
        if is_subcommand {
            field.kind = .SUBCOMMAND;
        } else {
            complain(analysis, name, tprint("%: a struct field is only supported as a subcommand; add `@Arg(subcommand)` (and an enum field marked `@Arg(subcommand)` to select it)", type_label(info)));
            field.kind = .INVALID;
        }
    } else if info.type == .ENUM && is_subcommand {
        field.kind = .SELECTOR;

        if (cast(*Type_Info_Enum) info).enum_type_flags & .FLAGS {
            complain(analysis, name, "an enum_flags cannot select a subcommand");
            field.kind = .INVALID;
        }
    } else {
        field.kind = classify_scalar(info);
        if field.kind == .INVALID {
            complain(analysis, name, tprint("unsupported field type: %. Use bool, an integer, a float, a string, an enum, a `[..] T` of those, or a struct marked `@Arg(subcommand)`", type_label(info)));
        }
    }

    for reading.problems complain(analysis, name, tprint("`@Arg`: %", it.message));
    for member.notes check_bare_note(analysis, name, it);

    arg := reading.value;

    field.positional = arg.positional;
    field.required = arg.required;
    field.hidden = arg.hidden;
    field.global = arg.global;
    field.optional = arg.optional;

    if arg.count {
        if field.kind != .INT && field.kind != .INVALID complain(analysis, name, "`@Arg(count)` needs an integer field");
        else if field.kind == .INT field.kind = .COUNT;
    }

    if arg.subcommand && field.kind != .SUBCOMMAND && field.kind != .SELECTOR && field.kind != .INVALID {
        complain(analysis, name, "`@Arg(subcommand)` goes on a struct field (one per subcommand) and on the enum field that selects it");
    }

    given :: (reading: Reflect.Reading(Arg), argument: string) -> bool {
        for reading.given if it == argument return true;
        return false;
    }

    if given(reading, "short") {
        if arg.short.count != 1 || !is_alnum_byte(arg.short[0]) {
            complain(analysis, name, tprint("`@Arg(short=\"%\")` needs a single letter or digit, as in `@Arg(short=\"c\")`", arg.short));
        } else {
            field.short = arg.short[0];
        }
    }

    if given(reading, "long") {
        if !arg.long.count || !is_name_text(arg.long) complain(analysis, name, tprint("`@Arg(long=\"%\")` needs a name of letters, digits, `-` and `_`, as in `@Arg(long=\"output-file\")`", arg.long));
        else field.long = arg.long;
    }

    if given(reading, "env") {
        if !arg.env.count || !is_name_text(arg.env) complain(analysis, name, tprint("`@Arg(env=\"%\")` needs an environment variable name, as in `@Arg(env=\"MY_TOOL_JOBS\")`", arg.env));
        else field.env = arg.env;
    }

    if given(reading, "value") {
        if !arg.value.count complain(analysis, name, "`@Arg(value=\"\")` needs a name to show in help, as in `@Arg(value=\"FILE\")`");
        else field.value_name = arg.value;
    }

    for arg.conflicts array_add(*field.conflicts, it);
    for arg.requires array_add(*field.requires, it);

    if given(reading, "range") && arg.range.low.text && arg.range.high.text {
        field.has_range = true;
        field.range_lo = arg.range.low.text;
        field.range_hi = arg.range.high.text;
    }

    return field;
}

is_alnum_byte :: (c: u8) -> bool {
    return (c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z") || (c >= #char "0" && c <= #char "9");
}

is_name_text :: (text: string) -> bool {
    for text {
        c := it;
        if !is_alnum_byte(c) && c != #char "-" && c != #char "_" return false;
    }

    return true;
}

find_field :: (fields: [] Field, name: string) -> *Field {
    for *fields if it.name == name return it;
    return null;
}

numeric_kind :: (kind: Field_Kind) -> bool {
    return kind == .INT || kind == .FLOAT || kind == .COUNT;
}

// Reads and validates every field of `T`. With `quiet`, problems are not reported (the caller
// that does report has already seen them).
analyze :: (T: Type, has_version: bool, quiet: bool) -> Analysis { // jailint: allow(cognitive_complexity)
    analysis: Analysis;
    analysis.quiet = quiet;
    struct_info := cast(*Type_Info_Struct) type_info(T);

    analysis.type_name = struct_info.name;
    analysis.declared = compiler_get_struct_location(get_current_workspace(), struct_info);

    for *member: struct_info.members {
        if member.flags & .CONSTANT continue;
        array_add(*analysis.fields, read_field(*analysis, member));
    }

    fields := analysis.fields;

    selectors := 0;
    subcommands := 0;

    for *field: fields {
        name := field.name;
        if help_meta_field(name) complain(*analysis, name, "this name is reserved by `Args.Help`; rename the field");
        if field.kind == .INVALID continue;

        if field.kind == .SELECTOR selectors += 1;
        if field.kind == .SUBCOMMAND subcommands += 1;

        if field.has_range && !numeric_kind(field.kind) && !(field.kind == .LIST && numeric_kind(field.element_kind)) {
            complain(*analysis, name, tprint("`@Arg(range(…))` needs a numeric field (an integer or a float), not %", type_label(field.info)));
        }

        if field.has_range && field.kind == .COUNT complain(*analysis, name, "`@Arg(range(…))` cannot be combined with `@Arg(count)`");

        if field.has_range && (field.kind == .INT || (field.kind == .LIST && field.element_kind == .INT)) {
            if contains(field.range_lo, #char ".") || contains(field.range_hi, #char ".") {
                complain(*analysis, name, "an integer field needs an integer `@Arg(range(…))`");
            }
        }

        if field.env.count {
            if field.kind == .LIST || field.kind == .SUBCOMMAND || field.kind == .SELECTOR complain(*analysis, name, "`@Arg(env=…)` is for options with a single value");
            if field.positional complain(*analysis, name, "`@Arg(env=…)` cannot be combined with `@Arg(positional)`");
        }

        if field.kind == .FLAG || field.kind == .COUNT || field.kind == .SUBCOMMAND || field.kind == .SELECTOR {
            if field.value_name.count complain(*analysis, name, "`@Arg(value=…)` names the value of an option; this field has none");
        }
        if field.required && (field.kind == .FLAG || field.kind == .COUNT || field.kind == .SUBCOMMAND || field.kind == .SELECTOR) {
            complain(*analysis, name, "`@Arg(required)` does not apply to flags and counters (and subcommands are required unless the selector is `@Arg(optional)`)");
        }

        if field.optional && field.kind != .SELECTOR complain(*analysis, name, "`@Arg(optional)` goes on the enum field that selects the subcommand");
        if field.global && (field.positional || field.kind == .SUBCOMMAND || field.kind == .SELECTOR) complain(*analysis, name, "`@Arg(global)` applies to options");

        if field.positional {
            if field.kind == .FLAG || field.kind == .COUNT || field.kind == .SUBCOMMAND || field.kind == .SELECTOR {
                complain(*analysis, name, "a positional must be a value, not a flag, counter or subcommand");
            }

            if field.short complain(*analysis, name, "`@Arg(short=…)` cannot be combined with `@Arg(positional)`");
            if field.long != kebab(name) complain(*analysis, name, "`@Arg(long=…)` cannot be combined with `@Arg(positional)`");
        }

        if field.kind == .SUBCOMMAND || field.kind == .SELECTOR {
            if field.short complain(*analysis, name, "`@Arg(short=…)` does not apply to subcommands");
        }
    }

    // Positionals: in declaration order, only the last may be a list, a required one may not
    // follow an optional one.
    last_positional: *Field;
    count := 0;

    for *field: fields {
        if !field.positional || field.kind == .INVALID continue;

        if last_positional && last_positional.kind == .LIST {
            complain(*analysis, last_positional.name, "only the last positional may be an array; this one is followed by another positional");
        }
        if last_positional && !last_positional.required && field.required {
            complain(*analysis, field.name, tprint("a required positional cannot follow the optional `%`; mark that one `@Arg(required)` too or reorder them", last_positional.name));
        }

        last_positional = field;
        count += 1;
    }

    if selectors > 1 complain(*analysis, "", "only one enum field can select the subcommand (`@Arg(subcommand)`)");
    if subcommands && !selectors complain(*analysis, "", "subcommand structs need an enum field marked `@Arg(subcommand)` that says which one was chosen");
    if selectors && !subcommands complain(*analysis, "", "the `@Arg(subcommand)` enum field has no subcommand struct fields to select");
    if subcommands && count complain(*analysis, "", "a command with subcommands cannot also take positionals");

    // The selector's values and the subcommand fields name each other.
    for *selector: fields {
        if selector.kind != .SELECTOR continue;

        enum_info := cast(*Type_Info_Enum) selector.info;
        for value_name: enum_info.names {
            matched := false;
            for fields if it.kind == .SUBCOMMAND && kebab(it.name) == kebab(value_name) matched = true;
            if !matched complain(*analysis, selector.name, tprint("the value `%` has no subcommand field named `%`", value_name, to_lower_copy(value_name,, temp)));
        }

        for *sub: fields {
            if sub.kind != .SUBCOMMAND continue;
            matched := false;
            for enum_info.names if kebab(it) == kebab(sub.name) matched = true;
            if !matched complain(*analysis, sub.name, tprint("the enum `%` has no value for this subcommand", enum_info.name));
        }
    }

    // Names: each long and short spelling once, and not the built-in --help/-h (--version/-V).
    taken_long: [..] string;
    taken_short: [..] u8;

    array_add(*taken_long, "help");
    array_add(*taken_short, #char "h");

    if has_version {
        array_add(*taken_long, "version");
        array_add(*taken_short, #char "V");
    }

    for *field: fields {
        if field.kind == .INVALID || field.positional || field.kind == .SELECTOR continue;

        longs: [..] string;

        array_add(*longs, field.long);
        if field.kind == .FLAG array_add(*longs, tprint("no-%", field.long));

        for spelling: longs {
            if field.kind == .SUBCOMMAND break;

            for taken_long if it == spelling {
                complain(*analysis, field.name, tprint("the long name `--%` is already used (by another option or built in); pick another with `@Arg(long=…)`", spelling));
            }

            array_add(*taken_long, spelling);
        }

        if field.kind == .SUBCOMMAND {
            for taken_sub: fields {
                if taken_sub.kind == .SUBCOMMAND && taken_sub.name != field.name && taken_sub.long == field.long {
                    complain(*analysis, field.name, tprint("the subcommand name `%` is used twice", field.long));
                }
            }

            continue;
        }

        if field.short {
            for taken_short if it == field.short {
                complain(*analysis, field.name, tprint("the short name `-%` is already used (by another option or built in)", short_text(field.short)));
            }

            array_add(*taken_short, field.short);
        }
    }

    // @conflicts / @requires name real fields.
    for *field: fields {
        for other: field.conflicts {
            target := find_field(fields, other);
            if !target complain(*analysis, field.name, tprint("`@Arg(conflicts(\"%\"))` names a field that does not exist", other));
            else if target == field complain(*analysis, field.name, "`@Arg(conflicts(…))` names the field itself");
            else if target.kind == .SUBCOMMAND || target.kind == .SELECTOR complain(*analysis, field.name, tprint("`@Arg(conflicts(\"%\"))` names a subcommand; conflicts are between options and positionals", other));
        }

        for other: field.requires {
            target := find_field(fields, other);
            if !target complain(*analysis, field.name, tprint("`@Arg(requires(\"%\"))` names a field that does not exist", other));
            else if target == field complain(*analysis, field.name, "`@Arg(requires(…))` names the field itself");
            else if target.kind == .SUBCOMMAND || target.kind == .SELECTOR complain(*analysis, field.name, tprint("`@Arg(requires(\"%\"))` names a subcommand; requirements are between options and positionals", other));
        }
    }

    return analysis;
}

// ---- source writing ----

// The display name of a field in messages: `--jobs`, or `<PATHS>` for a positional.
display_name :: (field: *Field) -> string {
    if field.positional {
        return tprint("<%>", ifx field.value_name.count then field.value_name else to_upper_copy(field.long,, temp));
    }

    return tprint("--%", field.long);
}

range_literal :: (field: *Field) -> string {
    if !field.has_range return "NO_RANGE";

    kind := ifx field.kind == .LIST then field.element_kind else field.kind;
    text := jai_quote(tprint("%..%", field.range_lo, field.range_hi));

    if kind == .FLOAT return tprint("Range.{ present = true, flo = %, fhi = %, text = % }", field.range_lo, field.range_hi, text);

    return tprint("Range.{ present = true, lo = %, hi = %, text = % }", field.range_lo, field.range_hi, text);
}

// The statements that convert `value` (a string variable in scope) into `destination`, with
// `display` naming the option in errors; on failure they return `failure`.
store_statement :: (field: *Field, destination: string, display: string, failure: string) -> string {
    kind := ifx field.kind == .LIST then field.element_kind else field.kind;
    if kind == .ENUM {
        return tprint("if !store_enum_%(state, %, value, %) return %;\n", field.name, display, destination, failure);
    }
    if kind == .FLAG {
        return tprint("if !store_flag_text(state, %, value, %) return %;\n", display, destination, failure);
    }

    return tprint("if !store_value(state, %, value, %, %) return %;\n", display, destination, range_literal(field), failure);
}

generate_command :: (analysis: *Analysis, has_version: bool) -> string { // jailint: allow(cognitive_complexity)
    out: String_Builder;
    fields := analysis.fields;

    // One conversion procedure per enum field.
    for *field: fields {
        enum_info: *Type_Info_Enum;
        element_text: string;

        if field.kind == .ENUM {
            enum_info = cast(*Type_Info_Enum) field.info;
            element_text = tprint("type_of(T.{}.%)", field.name);
        } else if field.kind == .LIST && field.element_kind == .ENUM {
            enum_info = cast(*Type_Info_Enum) field.element;
            element_text = tprint("type_of(T.{}.%[0])", field.name);
        } else continue;

        names: [..] string;
        for enum_info.names array_add(*names, kebab(it));

        print(*out, "store_enum_% :: (state: *Parse_State, display: string, text: string, dest: *%) -> bool {\n", field.name, element_text);
        append(*out, "    lowered := to_lower_copy(text,, temp);\n");

        for enum_info.names {
            print(*out, "    if lowered == % { dest.* = .%; return true; }\n", jai_quote(names[it_index]), it);
        }

        append(*out, "    bad_choice(state, display, text, .[");

        for names {
            if it_index append(*out, ", ");
            append(*out, jai_quote(it));
        }

        append(*out, "]);\n    return false;\n}\n");
    }

    // One procedure per option.
    for *field: fields {
        if field.positional || field.kind == .SUBCOMMAND || field.kind == .SELECTOR || field.kind == .INVALID continue;

        print(*out, "opt_% :: (state: *Parse_State, out: *T, set: *Is_Set(T), display: string, is_short: bool, rest: string, has_rest: bool, negated: bool) -> Outcome {\n", field.name);

        if field.kind == .FLAG {
            print(*out, "    if has_rest && !is_short return unexpected_value(state, display);\n    out.% = !negated;\n    set.% = true;\n    return .FLAG;\n", field.name, field.name);
        } else if field.kind == .COUNT {
            print(*out, "    if has_rest && !is_short return unexpected_value(state, display);\n    bump(*out.%);\n    set.% = true;\n    return .FLAG;\n", field.name, field.name);
        } else {
            append(*out, "    value: string;\n    if !take_value(state, display, rest, has_rest, is_short, *value) return .ERROR;\n");

            if field.kind == .LIST {
                print(*out, "    item: type_of(T.{}.%[0]);\n", field.name);
                print(*out, "    %", store_statement(field, "*item", "display", ".ERROR"));
                print(*out, "    array_add(*out.%, item);\n", field.name);
            } else {
                print(*out, "    %", store_statement(field, tprint("*out.%", field.name), "display", ".ERROR"));
                // A Color_Mode field takes effect at once, so errors and --help later on use it.
                if field.kind == .ENUM && field.info == type_info(Color_Mode) print(*out, "    set_color_mode(out.%);\n", field.name);
            }

            print(*out, "    set.% = true;\n    return .DONE;\n", field.name);
        }

        append(*out, "}\n");
    }

    // The option table.
    append(*out, "h_option :: (out_v: *void, set_v: *void, state: *Parse_State, name: string, is_short: bool, rest: string, has_rest: bool, only_globals: bool) -> Outcome {\n");
    append(*out, "    out := cast(*T) out_v;\n    set := cast(*Is_Set(T)) set_v;\n");

    for pass: 0..1 {
        has_any := false;

        for *field: fields {
            if field.positional || field.kind == .SUBCOMMAND || field.kind == .SELECTOR || field.kind == .INVALID continue;
            if pass == 0 && !field.short continue;
            has_any = true;
        }

        if !has_any continue;

        append(*out, ifx pass == 0 then "    if is_short {\n        if name == {\n" else "    if !is_short {\n        if name == {\n");

        for *field: fields {
            if field.positional || field.kind == .SUBCOMMAND || field.kind == .SELECTOR || field.kind == .INVALID continue;

            guard := ifx field.global then "" else "if only_globals return .NOT_FOUND; ";

            if pass == 0 {
                if !field.short continue;
                print(*out, "            case %; %return opt_%(state, out, set, %, true, rest, has_rest, false);\n", jai_quote(short_text(field.short)), guard, field.name, jai_quote(tprint("-%", short_text(field.short))));
            } else {
                print(*out, "            case %; %return opt_%(state, out, set, %, false, rest, has_rest, false);\n", jai_quote(field.long), guard, field.name, jai_quote(tprint("--%", field.long)));

                if field.kind == .FLAG {
                    print(*out, "            case %; %return opt_%(state, out, set, %, false, rest, has_rest, true);\n", jai_quote(tprint("no-%", field.long)), guard, field.name, jai_quote(tprint("--no-%", field.long)));
                }
            }
        }

        append(*out, "            case; return .NOT_FOUND;\n        }\n    }\n");
    }

    append(*out, "    return .NOT_FOUND;\n}\n");

    // Positionals.
    append(*out, "h_positional :: (out_v: *void, set_v: *void, state: *Parse_State, text: string) -> bool {\n");
    append(*out, "    out := cast(*T) out_v;\n    set := cast(*Is_Set(T)) set_v;\n    index := state.positional_index;\n    state.positional_index += 1;\n    value := text;\n");
    position := 0;

    for *field: fields {
        if !field.positional || field.kind == .INVALID continue;

        display := jai_quote(display_name(field));

        if field.kind == .LIST {
            print(*out, "    if index >= % {\n        item: type_of(T.{}.%[0]);\n        %", position, field.name, store_statement(field, "*item", display, "false"));
            print(*out, "        array_add(*out.%, item);\n        set.% = true;\n        return true;\n    }\n", field.name, field.name);
        } else {
            print(*out, "    if index == % {\n        %", position, store_statement(field, tprint("*out.%", field.name), display, "false"));
            print(*out, "        set.% = true;\n        return true;\n    }\n", field.name);
        }

        position += 1;
    }

    append(*out, "    fail(state, .UNEXPECTED_ARGUMENT, text, text, \"unexpected argument `%`\", text);\n    return false;\n}\n");

    // Subcommands.
    append(*out, "h_subcommand :: (out_v: *void, set_v: *void, state: *Parse_State, name: string) -> Outcome {\n");
    selector: *Field;
    for *field: fields if field.kind == .SELECTOR selector = field;

    if selector {
        append(*out, "    out := cast(*T) out_v;\n    set := cast(*Is_Set(T)) set_v;\n    if name == {\n");
        enum_info := cast(*Type_Info_Enum) selector.info;

        for *field: fields {
            if field.kind != .SUBCOMMAND continue;

            value_name: string;
            for enum_info.names if kebab(it) == kebab(field.name) value_name = it;

            print(*out, "        case %;\n", jai_quote(field.long));
            print(*out, "            out.% = .%;\n            set.% = true;\n", selector.name, value_name, selector.name);
            append(*out, "            link := Global_Link.{ out = out_v, set = set_v, handle = h_option, next = state.globals };\n            state.globals = *link;\n");
            print(*out, "            array_add(*state.path, %);\n", jai_quote(field.long));
            print(*out, "            ok := parse_command(type_of(T.{}.%), help.%, state, *out.%, *set.%);\n", field.name, field.name, field.name, field.name);
            append(*out, "            state.globals = link.next;\n            return ifx ok then Outcome.DONE else Outcome.ERROR;\n");
        }

        append(*out, "    }\n");
    }

    append(*out, "    return .NOT_FOUND;\n}\n");

    // Defaults from the environment, required options, conflicts.
    append(*out, "h_finish :: (out_v: *void, set_v: *void, state: *Parse_State) -> bool {\n");
    append(*out, "    out := cast(*T) out_v;\n    set := cast(*Is_Set(T)) set_v;\n");

    for *field: fields {
        if !field.env.count || field.kind == .INVALID continue;

        print(*out, "    if !set.% {\n        env := environment_lookup(state, %);\n        if env.count {\n            value := env;\n", field.name, jai_quote(field.env));
        display := jai_quote(tprint("$%", field.env));

        print(*out, "            %", store_statement(field, tprint("*out.%", field.name), display, "false"));
        print(*out, "            set.% = true;\n        }\n    }\n", field.name);
    }

    if selector && !selector.optional {
        print(*out, "    if !set.% {\n        fail(state, .MISSING_COMMAND, \"\", \"\", \"a subcommand is required\");\n        return false;\n    }\n", selector.name);
    }

    for *field: fields {
        if !field.required || field.kind == .INVALID continue;
        print(*out, "    if !set.% {\n        fail(state, .MISSING_REQUIRED, %, \"\", \"the % `%` is required\");\n        return false;\n    }\n", field.name, jai_quote(display_name(field)), ifx field.positional then "argument" else "option", display_name(field));
    }

    for *field: fields {
        if field.kind == .INVALID continue;

        for other: field.conflicts {
            target := find_field(fields, other);
            if !target continue;
            print(*out, "    if set.% && set.% {\n        fail(state, .CONFLICT, %, %, \"`%` cannot be used with `%`\");\n        return false;\n    }\n", field.name, other, jai_quote(display_name(field)), jai_quote(display_name(target)), display_name(field), display_name(target));
        }

        for other: field.requires {
            target := find_field(fields, other);
            if !target continue;
            print(*out, "    if set.% && !set.% {\n        fail(state, .REQUIRES, %, %, \"`%` requires `%`\");\n        return false;\n    }\n", field.name, other, jai_quote(display_name(field)), jai_quote(display_name(target)), display_name(field), display_name(target));
        }
    }

    append(*out, "    return true;\n}\n");

    append(*out, "handlers: Command_Handlers;\nhandlers.option = h_option;\nhandlers.positional = h_positional;\nhandlers.subcommand = h_subcommand;\nhandlers.finish = h_finish;\n");
    print(*out, "handlers.has_subcommands = %;\n", ifx selector then "true" else "false");
    print(*out, "handlers.has_version = %;\n", ifx has_version then "true" else "false");
    append(*out, "return run_command(*handlers, out, set, state);\n");

    return builder_to_string(*out);
}

// The statements of `describe` that fill a Command_Spec.
generate_description :: (analysis: *Analysis) -> string {
    out: String_Builder;

    for *field: analysis.fields {
        if field.kind == .INVALID || field.kind == .SELECTOR continue;

        if field.kind == .SUBCOMMAND {
            print(*out, "array_add(*spec.subcommands, describe(type_of(T.{}.%), help.%, %));\n", field.name, field.name, jai_quote(field.long));
            continue;
        }

        append(*out, "{\n    option: Option_Spec;\n");
        print(*out, "    option.field = %;\n    option.long = %;\n", jai_quote(field.name), jai_quote(field.long));
        if field.short print(*out, "    option.short = %;\n", cast(s64) field.short);
        if field.env.count print(*out, "    option.env = %;\n", jai_quote(field.env));
        if field.value_name.count print(*out, "    option.value_name = %;\n", jai_quote(field.value_name));
        if !field.hidden print(*out, "    option.help = help.%;\n", field.name);

        kind_name := "VALUE";
        if field.kind == .FLAG kind_name = "FLAG";
        else if field.kind == .COUNT kind_name = "COUNT";
        else if field.kind == .LIST kind_name = "LIST";

        print(*out, "    option.kind = .%;\n", kind_name);
        print(*out, "    option.required = %;\n    option.hidden = %;\n    option.global = %;\n", field.required, field.hidden, field.global);
        if field.kind == .FLAG && !field.positional print(*out, "    option.negatable = true;\n");

        enum_info: *Type_Info_Enum;
        if field.kind == .ENUM enum_info = cast(*Type_Info_Enum) field.info;
        if field.kind == .LIST && field.element_kind == .ENUM enum_info = cast(*Type_Info_Enum) field.element;

        if enum_info {
            append(*out, "    option.choices = .[");

            for enum_info.names {
                if it_index append(*out, ", ");
                append(*out, jai_quote(kebab(it)));
            }

            append(*out, "];\n");
        }

        if field.kind == .FLAG print(*out, "    if defaults.% option.default_text = \"true\";\n", field.name);

        if field.kind == .INT || field.kind == .FLOAT || field.kind == .STRING || field.kind == .ENUM {
            print(*out, "    option.default_text = default_text(defaults.%);\n", field.name);
        }

        if field.has_range print(*out, "    option.range_text = %;\n", jai_quote(tprint("%..%", field.range_lo, field.range_hi)));

        print(*out, "    array_add(*spec.%, option);\n}\n", ifx field.positional then "positionals" else "options");
    }

    selector: *Field;
    for *field: analysis.fields if field.kind == .SELECTOR selector = field;
    if selector print(*out, "spec.subcommand_required = %;\n", !selector.optional);

    return builder_to_string(*out);
}

// Warns about options with no help text. Runs in the compiler.
warn_missing_help :: (type_name: string, field: string, text: string, file: string, line: s64, character: s64) {
    if text.count return;
    message := tprint("Args: %.%: no help text; add `%` to the Args.Help literal, or mark the field `@Arg(hidden)`", type_name, field, field);
    compiler_report(file, line, character, message, mode = .WARNING);
}

generate_help_checks :: (analysis: *Analysis) -> string {
    out: String_Builder;

    for *field: analysis.fields {
        if field.kind == .INVALID || field.kind == .SELECTOR || field.kind == .SUBCOMMAND || field.hidden continue;
        at := analysis.declared;
        print(*out, "#run warn_missing_help(%, %, help.%, %, %, %);\n", jai_quote(analysis.type_name), jai_quote(field.name), field.name, jai_quote(at.fully_pathed_filename), at.line_number, at.character_number);
    }

    return builder_to_string(*out);
}

// ---- the Help and Is_Set structs ----

is_subcommand_member :: (member: *Type_Info_Struct_Member) -> bool {
    return member.type.type == .STRUCT && arg_note(member).value.subcommand;
}

help_members :: (T: Type) -> string {
    out: String_Builder;
    struct_info := cast(*Type_Info_Struct) type_info(T);

    for *member: struct_info.members {
        if member.flags & .CONSTANT continue;
        if help_meta_field(member.name) continue;
        if member.type.type == .ENUM && arg_note(member).value.subcommand continue;
        if arg_note(member).value.hidden continue;
        if is_subcommand_member(member) print(*out, "%: Help(type_of(T.{}.%));\n", member.name, member.name);
        else print(*out, "%: string;\n", member.name);
    }

    return builder_to_string(*out);
}

set_members :: (T: Type) -> string {
    out: String_Builder;
    struct_info := cast(*Type_Info_Struct) type_info(T);

    for *member: struct_info.members {
        if member.flags & .CONSTANT continue;
        if is_subcommand_member(member) print(*out, "%: Is_Set(type_of(T.{}.%));\n", member.name, member.name);
        else print(*out, "%: bool;\n", member.name);
    }

    return builder_to_string(*out);
}
