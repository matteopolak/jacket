// Shared by the compile-time halves of Json and Toml: reading a struct's members and their
// `@json(...)`/`@toml(...)` notes into a plan, the checks on that plan, the generator state, the
// integer limits of generated reads, and the free code of the types both formats own memory
// for. `#load`ed into each module after derive-notes, so it adds no public names.
//
// What differs between the formats comes in through a `Hooks` constant (the module's `HOOKS`),
// which the calls below take, and the diagnostic prefix `FORMAT_NAME` that each module declares
// next to its `#load`.
//
// Everything here runs inside the compiler. Nothing here is called at run time.

#scope_module

// ---- options ----

// One `name` or `name=value` of a `@json(...)`-style note.
Option :: struct {
    name: string;
    value: string;
    has_value: bool;
    quoted: bool;
}

// How a format writes its notes.
Note_Syntax :: struct {
    note: string; // the note's name: `json` for `@json(...)`
    list_options: [] string; // options whose value is a list, so its commas do not split the note
    space_mark: string; // a byte that stands for a space in an unquoted value, or ""
}

// The options inside the `syntax.note(...)` notes of a member or struct.
read_options :: (notes: [] string, syntax: Note_Syntax) -> [..] Option {
    options: [..] Option;
    opening := tprint("%(", syntax.note);

    for note: notes {
        if !begins_with(note, opening) || !ends_with(note, ")") continue;

        rest := slice(note, opening.count, note.count - opening.count - ")".count);

        while rest.count {
            found, piece, after := split_note_option(rest);

            if !found {
                piece = rest;
                after = "";
            }

            // Spaces after commas and around `=` are allowed: `@json(skip, rename = "id")`.
            piece = trim(piece);

            option: Option;
            equals := find_index_from_left(piece, #char "=");

            if equals >= 0 {
                option.name = trim(slice(piece, 0, equals));
                option.value = trim(slice(piece, equals + 1, piece.count - equals - 1));
                option.has_value = true;

                if begins_with(option.value, "\"") {
                    option.quoted = true;
                    decoded, ok := unquote(option.value);
                    if !ok compiler_report(tprint("%: invalid escape in a quoted @% option value", FORMAT_NAME, syntax.note));

                    option.value = decoded;
                }

                // A note ends at the first space, so the mark stands for one in a value.
                if syntax.space_mark.count {
                    option.value = copy_string(option.value,, temp);
                    replace_chars(option.value, syntax.space_mark, #char " ");
                }
            } else {
                option.name = piece;
            }

            listed := false;
            for syntax.list_options if options.count && options[options.count - 1].name == it listed = true;

            // `tags=circle,rect` is one option whose value has commas.
            if !option.has_value && listed {
                // Widen the value to the end of this name; the spaces between are trimmed per name.
                names := *options[options.count - 1].value;
                names.* = string.{ piece.data + piece.count - names.data, names.data };
            } else if option.name.count {
                array_add(*options, option);
            }

            rest = after;
        }
    }

    return options;
}

// ---- diagnostics ----

complain :: (type_name: string, field: string, message: string) {
    where := ifx field.count then tprint("%.%", type_name, field) else type_name;
    compiler_report(tprint("%: %: %", FORMAT_NAME, where, message));
}

// ---- hash tables ----

// A `Table(Key, Value)`: recognized by its name and its `entries`.
is_hash_table :: (info: *Type_Info) -> bool {
    if info.type != .STRUCT return false;

    struct_info := cast(*Type_Info_Struct) info;

    if !begins_with(struct_info.name, "Table") return false;

    for struct_info.members if it.name == "entries" return true;

    return false;
}

// The key and value types of a `Table`, read from its entries.
hash_table_types :: (info: *Type_Info) -> key: *Type_Info, value: *Type_Info {
    key: *Type_Info;
    value: *Type_Info;

    for (cast(*Type_Info_Struct) info).members {
        if it.name != "entries" continue;

        entry := cast(*Type_Info_Struct) (cast(*Type_Info_Array) it.type).element_type;

        for entry.members {
            if it.name == "key" key = it.type;
            if it.name == "value" value = it.type;
        }
    }

    return key, value;
}

// ---- the plan of a struct ----

// What a member says about how it is coded. `Leaf_Extra` holds what only one format has.
Leaf_Of :: struct(Leaf_Extra: Type, Plan_Extra: Type) {
    member: string; // the Jai name
    path: string; // from the struct being coded, through flattened structs: `address.zip`
    owner: string; // the path of the struct that declares it, "" for the struct being coded
    info: *Type_Info;
    key: string;
    aliases: [..] string;
    skip_serializing: bool;
    skip_deserializing: bool;
    skip_if: string;
    optional: bool;

    using extra: Leaf_Extra;
}

Plan_Of :: struct(Leaf_Extra: Type, Plan_Extra: Type) {
    type_name: string;
    ok := true;
    deny_unknown: bool;
    leaves: [..] Leaf_Of(Leaf_Extra, Plan_Extra);

    using extra: Plan_Extra;
}

// What a format adds to the shared reading of notes.
Hooks :: struct(Leaf_Extra: Type, Plan_Extra: Type) {
    syntax: Note_Syntax;

    // For the messages about an option that needs a value: `needs a <key_noun>, as in
    // `@json(rename=<key_example>)``.
    key_noun: string;
    key_example: string;

    // The lists the message about an unknown option ends with.
    member_options: string;
    struct_options: string;

    // A member's option that is the format's own. Says whether it was one, and whether it was valid.
    read_option: (plan: *Plan_Of(Leaf_Extra, Plan_Extra), leaf: *Leaf_Of(Leaf_Extra, Plan_Extra), member: *Type_Info_Struct_Member, option: Option) -> handled: bool, ok: bool;

    // After every option of a member was read; says whether the member is fine.
    finish_leaf: (plan: *Plan_Of(Leaf_Extra, Plan_Extra), leaf: *Leaf_Of(Leaf_Extra, Plan_Extra), member: *Type_Info_Struct_Member, struct_rule: Rename_Rule) -> bool;

    // A struct's option that is the format's own; `top` is whether the struct is the one coded.
    read_struct_option: (plan: *Plan_Of(Leaf_Extra, Plan_Extra), option: Option, top: bool) -> bool;

    // Whether a member of this type can be flattened into the struct that holds it.
    can_flatten: (info: *Type_Info) -> bool;

    // After the leaves of the struct being coded were collected.
    check_plan: (plan: *Plan_Of(Leaf_Extra, Plan_Extra));
}

// Reads the options of one member. Reports bad ones and says whether all were fine.
read_leaf :: (plan: *Plan_Of($L, $P), leaf: *Leaf_Of(L, P), member: *Type_Info_Struct_Member, struct_rule: Rename_Rule, optional_from_struct: bool, flatten: *bool, hooks: Hooks(L, P)) -> bool {
    ok := true;
    renamed := false;

    leaf.member = member.name;
    leaf.info = member.type;
    leaf.optional = optional_from_struct;

    for option: read_options(member.notes, hooks.syntax) {
        name := option.name;

        if name == "rename" {
            if !option.has_value || (!option.value.count && !option.quoted) {
                complain(plan.type_name, member.name, tprint("`rename=` needs a %, as in `@%(rename=%)`", hooks.key_noun, hooks.syntax.note, hooks.key_example));
                ok = false;
            } else {
                leaf.key = copy_string(option.value,, temp);
                renamed = true;
            }
        } else if name == "alias" {
            if !option.has_value || !option.value.count {
                complain(plan.type_name, member.name, tprint("`alias=` needs a %, as in `@%(alias=%)`", hooks.key_noun, hooks.syntax.note, hooks.key_example));
                ok = false;
            } else {
                array_add(*leaf.aliases, copy_string(option.value,, temp));
            }
        } else if name == "skip" {
            leaf.skip_serializing = true;
            leaf.skip_deserializing = true;
        } else if name == "skip_serializing" {
            leaf.skip_serializing = true;
        } else if name == "skip_deserializing" {
            leaf.skip_deserializing = true;
        } else if name == "skip_serializing_if" {
            if option.value != "empty" && option.value != "zero" && option.value != "null" {
                complain(plan.type_name, member.name, "`skip_serializing_if=` takes `empty`, `zero` or `null`");
                ok = false;
            } else {
                leaf.skip_if = copy_string(option.value,, temp);
            }
        } else if name == "default" {
            leaf.optional = true;
        } else if name == "flatten" {
            flatten.* = true;
        } else {
            handled, valid := hooks.read_option(plan, leaf, member, option);

            if !handled {
                complain(plan.type_name, member.name, tprint("unknown option `%` in @%. The options are %", name, hooks.syntax.note, hooks.member_options));
                ok = false;
            } else if !valid {
                ok = false;
            }
        }
    }

    if !hooks.finish_leaf(plan, leaf, member, struct_rule) ok = false;

    if !renamed leaf.key = apply_rule(member.name, struct_rule);

    return ok;
}

// Adds the members of `info` to the plan; a flattened struct's members are added in place.
collect_leaves :: (plan: *Plan_Of($L, $P), info: *Type_Info_Struct, path_prefix: string, struct_rule: Rename_Rule, optional: bool, top: bool, hooks: Hooks(L, P)) {
    if info.textual_flags & .UNION {
        complain(plan.type_name, "", tprint("%: unions cannot be coded", info.name));
        plan.ok = false;

        return;
    }

    deny := false;
    default_all := false;
    rule := Rename_Rule.NONE;

    for option: read_options(info.notes, hooks.syntax) {
        name := option.name;

        if name == "rename_all" {
            parsed, valid := parse_rule(option.value);

            if !valid {
                complain(plan.type_name, "", tprint("unknown rename rule `%`", option.value));
                plan.ok = false;
            } else {
                rule = parsed;
            }
        } else if name == "default" {
            default_all = true;
        } else if name == "deny_unknown_fields" {
            deny = true;
        } else if !hooks.read_struct_option(plan, option, top) {
            complain(plan.type_name, "", tprint("unknown option `%` in @% on a struct. The options are %", name, hooks.syntax.note, hooks.struct_options));
            plan.ok = false;
        }
    }

    if top plan.deny_unknown = deny;

    for *member: info.members {
        if member.flags & .CONSTANT continue;

        leaf: Leaf_Of(L, P);
        flatten := false;

        if !read_leaf(plan, *leaf, member, rule, default_all || optional, *flatten, hooks) plan.ok = false;

        path := ifx path_prefix.count then tprint("%.%", path_prefix, member.name) else member.name;

        if flatten {
            if leaf.skip_serializing && leaf.skip_deserializing continue;

            if member.type.type != .STRUCT || !hooks.can_flatten(member.type) {
                complain(plan.type_name, member.name, tprint("`flatten` needs a struct field, not %", type_label(member.type)));
                plan.ok = false;

                continue;
            }

            collect_leaves(plan, cast(*Type_Info_Struct) member.type, path, Rename_Rule.NONE, leaf.optional, false, hooks);

            continue;
        }

        leaf.path = copy_string(path,, temp);
        leaf.owner = copy_string(path_prefix,, temp);

        array_add(*plan.leaves, leaf);
    }
}

// The plan of a struct, with the members that claim the same key reported.
analyze_info :: (info: *Type_Info_Struct, $L: Type, $P: Type, hooks: Hooks(L, P)) -> Plan_Of(L, P) {
    plan: Plan_Of(L, P);

    plan.type_name = info.name;

    collect_leaves(*plan, info, "", Rename_Rule.NONE, false, true, hooks);
    hooks.check_plan(*plan);

    // Two members must not claim the same key.
    for i: 0..plan.leaves.count - 1 {
        first := plan.leaves[i];

        if first.skip_deserializing continue;

        for j: i + 1..plan.leaves.count - 1 {
            second := plan.leaves[j];

            if second.skip_deserializing continue;

            names: [..] string;

            array_add(*names, first.key);
            for first.aliases array_add(*names, it);

            for name: names {
                clash := second.key == name;
                for second.aliases if it == name clash = true;

                if clash {
                    complain(plan.type_name, second.member, tprint("the key `%` is also used by `%`", name, first.member));
                    plan.ok = false;
                }
            }
        }
    }

    return plan;
}

// ---- generated source ----

Gen :: struct {
    out: String_Builder;
    uid: int;
    ok := true;
    type_name: string;
    field: string;
}

fail :: (g: *Gen, message: string) {
    g.ok = false;
    complain(g.type_name, g.field, message);
}

next_id :: (g: *Gen) -> int {
    g.uid += 1;

    return g.uid;
}

// `*x`, except that `p.*` is just `p`.
address_of :: (expression: string) -> string {
    if ends_with(expression, ".*") return slice(expression, 0, expression.count - 2);

    return tprint("*%", expression);
}

// ---- integers ----

signed_limits :: (size: s64) -> s64, s64 {
    if size == 1 return -128, 127;
    if size == 2 return -32768, 32767;
    if size == 4 return -2147483648, 2147483647;

    return -9223372036854775807 - 1, 9223372036854775807;
}

unsigned_limit :: (size: s64) -> u64 {
    if size == 1 return 255;
    if size == 2 return 65535;
    if size == 4 return 4294967295;

    return 0xffff_ffff_ffff_ffff;
}

// `unsigned_limit` as Jai source, the largest value in the form it is written in elsewhere.
unsigned_limit_text :: (size: s64) -> string {
    if size == 8 return "0xffff_ffff_ffff_ffff";

    return tprint("%", unsigned_limit(size));
}

// `value` as Jai source; the lowest s64 has no literal of its own.
number_text :: (value: s64) -> string {
    if value == (-9223372036854775807 - 1) return "(-9223372036854775807 - 1)";

    return tprint("%", value);
}

// ---- freeing ----

// Whether a value of this type can own memory.
owns_memory :: (info: *Type_Info) -> bool {
    if info.type == {
        case .STRING; return true;
        case .POINTER; return true;
        case .STRUCT; return true;
        case .ARRAY;
            array := cast(*Type_Info_Array) info;

            if array.array_type == .FIXED return owns_memory(array.element_type);

            return true;
        case; // Other members deliberately do nothing.
    }

    return false;
}

// What a format adds to the free code: its structs. `emit` is the format's `emit_free`, so that
// what a struct holds is released the way the format releases it.
Free_Struct :: #type (g: *Gen, out: *String_Builder, target: string, info: *Type_Info, default: string);

// Releases the elements of `target` (an array or view), one `for` loop. `default` is what a fixed
// array held before it was decoded, element by element, or "" for zero values. With `limit`, only
// the elements before that index are released.
emit_free_elements :: (g: *Gen, out: *String_Builder, target: string, element: *Type_Info, emit_struct: Free_Struct, default := "", limit := "") {
    if !owns_memory(element) return;

    id := next_id(g);
    element_default := "";

    if default.count || limit.count {
        print(out, "for *item_%, at_%: % {\n", id, id, target);
        if limit.count print(out, "if at_% >= % break;\n", id, limit);
        if default.count element_default = tprint("%[at_%]", default, id);
    } else {
        print(out, "for *item_%: % {\n", id, target);
    }

    emit_free_value(g, out, tprint("item_%.*", id), element, element_default, emit_struct);
    print(out, "}\n");
}

// Writes the statements that free what `target` owns and reset it. `default` is an expression
// for the value a field has when it was not decoded, or "" for the zero value. Blocks are freed
// through `*void`, so the module's own `free` for a value type is never picked for the block.
// Structs are the format's: `emit_struct` writes them.
emit_free_value :: (g: *Gen, out: *String_Builder, target: string, info: *Type_Info, default: string, emit_struct: Free_Struct) {
    if info.type == {
        case .STRING;
            if default.count print(out, "if %.count && %.data != (%).data { free(%.data); }\n% = %;\n", target, target, default, target, target, default);
            else print(out, "if %.count { free(%.data); }\n% = \"\";\n", target, target, target);
        case .POINTER;
            pointee := (cast(*Type_Info_Pointer) info).pointer_to;

            if pointee.type == .VOID return;

            if default.count print(out, "if % != (%) {\n", target, default);
            else print(out, "if % != null {\n", target);

            emit_free_value(g, out, tprint("%.*", target), pointee, "", emit_struct);
            print(out, "free(cast(*void) %);\n}\n% = %;\n", target, target, ifx default.count then default else "null");
        case .ARRAY;
            array := cast(*Type_Info_Array) info;

            if array.array_type == .FIXED {
                emit_free_elements(g, out, target, array.element_type, emit_struct, default);

                return;
            }

            if default.count print(out, "if %.data != (%).data {\n", target, default);
            else print(out, "if %.data {\n", target);

            emit_free_elements(g, out, target, array.element_type, emit_struct);

            if array.array_type == .VIEW {
                print(out, "free(cast(*void) %.data);\n", target);

                if default.count print(out, "% = %;\n", target, default);
                else print(out, "%.data = null;\n%.count = 0;\n", target, target);
            } else if default.count {
                print(out, "array_free(%);\n% = %;\n", target, target, default);
            } else {
                print(out, "array_reset(%);\n", address_of(target));
            }

            print(out, "}\n");
        case .STRUCT;
            emit_struct(g, out, target, info, default);
        case; // Other members deliberately do nothing.
    }
}

// A `Table` of values: its entries are released, then the table. The keys are strings, or the
// format would not have accepted the type.
emit_free_table :: (g: *Gen, out: *String_Builder, target: string, info: *Type_Info, emit_struct: Free_Struct) {
    key, element := hash_table_types(info);
    id := next_id(g);

    print(out, "for *entry_%, key_%: % {\n", id, id, target);
    if key.type == .STRING print(out, "if key_%.count { free(key_%.data); }\n", id, id);

    emit_free_value(g, out, tprint("entry_%.*", id), element, "", emit_struct);
    print(out, "}\ndeinit(%);\n", address_of(target));
}

// A plain struct is freed by the procedure the format generates for its type (`free_json_fields`).
emit_free_fields :: (g: *Gen, out: *String_Builder, target: string, default: string, freer: string) {
    if default.count {
        print(out, "%(%, %);\n", freer, address_of(target), address_of(default));
    } else {
        id := next_id(g);

        print(out, "{\ndefault_%: type_of(%);\n%(%, *default_%);\n}\n", id, target, freer, address_of(target), id);
    }
}
