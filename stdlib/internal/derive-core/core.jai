// Shared by the compile-time halves of Json and Toml: reading a struct's members and their
// `@Json(...)`/`@Toml(...)` notes into a plan, the checks on that plan, the generator state, the
// integer limits of generated reads, and the free code of the types both formats own memory
// for. `#load`ed into each module after derive-notes, so it adds no public names.
//
// What differs between the formats comes in through a `Hooks` constant (the module's `HOOKS`),
// which the calls below take, and the diagnostic prefix `FORMAT_NAME` that each module declares
// next to its `#load`.
//
// Everything here runs inside the compiler. Nothing here is called at run time.

#scope_module

// ---- notes ----

// What `@Json(...)` and `@Toml(...)` both take on a field. Each format's note struct holds these
// with `using`.
Member_Options :: struct {
    rename: string; @Example("userId")
    alias: [] string; @Example("userId")
    rename_all: string; @Example("camelCase")
    skip: bool;
    skip_serializing: bool;
    skip_deserializing: bool;
    skip_serializing_if: string; @OneOf("empty", "zero", "null") @Example("empty")
    default: bool;
    flatten: bool;
}

// What both take on a struct.
Struct_Options :: struct {
    rename_all: string; @Example("camelCase")
    default: bool;
    deny_unknown_fields: bool;
}

// The `N` note of `notes`, with what is wrong with it reported for `type_name.field`.
read_format_note :: (notes: [] string, type_name: string, field: string, $N: Type) -> Reflect.Reading(N), ok: bool {
    reading := Reflect.read_note(notes, N,, temp);

    if reading.similar {
        compiler_report(tprint("%: %: `@%` is not read; did you mean `@%`?", FORMAT_NAME, type_name, reading.similar, FORMAT_NAME), mode = .WARNING);
    }

    for reading.problems complain(type_name, field, tprint("`@%`: %", FORMAT_NAME, it.message));

    return reading, reading.problems.count == 0;
}

// Whether the note set `argument`.
given :: (names: [] string, argument: string) -> bool {
    for names if it == argument return true;

    return false;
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

// What a format adds to the shared reading of notes. `Member_Note` and `Struct_Note` are what its
// note takes on a field and on a struct; each holds the shared options with `using`.
Hooks :: struct(Leaf_Extra: Type, Plan_Extra: Type, Member_Note: Type, Struct_Note: Type) {
    // The format's own options of a member, after the shared ones were read. Says whether all were valid.
    read_member: (plan: *Plan_Of(Leaf_Extra, Plan_Extra), leaf: *Leaf_Of(Leaf_Extra, Plan_Extra), member: *Type_Info_Struct_Member, note: Member_Note, names: [] string) -> bool;

    // After every option of a member was read; says whether the member is fine.
    finish_leaf: (plan: *Plan_Of(Leaf_Extra, Plan_Extra), leaf: *Leaf_Of(Leaf_Extra, Plan_Extra), member: *Type_Info_Struct_Member, struct_rule: Rename_Rule) -> bool;

    // The format's own options of a struct; `top` is whether the struct is the one coded.
    read_struct: (plan: *Plan_Of(Leaf_Extra, Plan_Extra), note: Struct_Note, top: bool);

    // Whether a member of this type can be flattened into the struct that holds it.
    can_flatten: (info: *Type_Info) -> bool;

    // After the leaves of the struct being coded were collected.
    check_plan: (plan: *Plan_Of(Leaf_Extra, Plan_Extra));
}

// The rule `rename_all` names, or `.NONE` after complaining that it names none.
rename_rule :: (type_name: string, field: string, text: string) -> Rename_Rule, bool {
    rule, valid := parse_rule(text);

    if !valid complain(type_name, field, tprint("unknown rename rule `%`. The rules are lowercase, UPPERCASE, camelCase, PascalCase, snake_case, SCREAMING_SNAKE_CASE, kebab-case and SCREAMING-KEBAB-CASE", text));

    return rule, valid;
}

// Reads the note of one member. Reports what is wrong and says whether all was fine.
read_leaf :: (plan: *Plan_Of($L, $P), leaf: *Leaf_Of(L, P), member: *Type_Info_Struct_Member, struct_rule: Rename_Rule, optional_from_struct: bool, flatten: *bool, hooks: Hooks(L, P, $M, $S)) -> bool {
    leaf.member = member.name;
    leaf.info = member.type;
    leaf.optional = optional_from_struct;

    reading, ok := read_format_note(member.notes, plan.type_name, member.name, M);
    note := reading.value;
    renamed := given(reading.given, "rename");

    if renamed leaf.key = note.rename;

    for note.alias {
        if !it.count {
            complain(plan.type_name, member.name, "`alias` needs a key, not an empty string");
            ok = false;
        }

        array_add(*leaf.aliases, it);
    }

    leaf.skip_serializing = note.skip || note.skip_serializing;
    leaf.skip_deserializing = note.skip || note.skip_deserializing;
    leaf.skip_if = note.skip_serializing_if;

    if note.default leaf.optional = true;

    flatten.* = note.flatten;

    if !hooks.read_member(plan, leaf, member, note, reading.given) ok = false;
    if !hooks.finish_leaf(plan, leaf, member, struct_rule) ok = false;

    if !renamed leaf.key = apply_rule(member.name, struct_rule);

    return ok;
}

// Adds the members of `info` to the plan; a flattened struct's members are added in place.
collect_leaves :: (plan: *Plan_Of($L, $P), info: *Type_Info_Struct, path_prefix: string, struct_rule: Rename_Rule, optional: bool, top: bool, hooks: Hooks(L, P, $M, $S)) {
    if info.textual_flags & .UNION {
        complain(plan.type_name, "", tprint("%: unions cannot be coded", info.name));
        plan.ok = false;

        return;
    }

    reading, fine := read_format_note(info.notes, plan.type_name, "", S);
    note := reading.value;
    rule := Rename_Rule.NONE;

    if !fine plan.ok = false;

    if given(reading.given, "rename_all") {
        parsed, valid := rename_rule(plan.type_name, "", note.rename_all);

        if valid rule = parsed;
        else plan.ok = false;
    }

    hooks.read_struct(plan, note, top);

    if top plan.deny_unknown = note.deny_unknown_fields;

    for *member: info.members {
        if member.flags & .CONSTANT continue;

        leaf: Leaf_Of(L, P);
        flatten := false;

        if !read_leaf(plan, *leaf, member, rule, note.default || optional, *flatten, hooks) plan.ok = false;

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
analyze_info :: (info: *Type_Info_Struct, $L: Type, $P: Type, hooks: Hooks(L, P, $M, $S)) -> Plan_Of(L, P) {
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
