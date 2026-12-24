// Compile-time half of Json: reads a type's members and their @json notes, rejects bad
// declarations with a message naming the field, and writes the Jai source of the encoder and
// decoder for it. json_encode and json_decode `#insert` that source, so every type gets
// straight-line code with its field names, keys and types baked in.
//
// Everything here runs inside the compiler. Nothing here is called at run time.

#scope_module

// ---- analysis ----

// What a field says about the enums and variants inside its type (neither has notes of its own).
Enum_Style :: struct {
    rule: Rename_Rule;
    as_number: bool;

    // For a Variant: how its case is named and tagged (see variant.jai).
    variant_rule: Rename_Rule;
    tag: string;
    content: string;
    untagged: bool;
    tags: [] string;
}

// `style` as Jai source, for the `$style` argument of a call to a generated procedure.
style_literal :: (style: Enum_Style) -> string {
    tags: String_Builder;

    for style.tags {
        if it_index append(*tags, ", ");
        append(*tags, jai_quote(it));
    }

    return tprint("Enum_Style.{ rule = .%, as_number = %, variant_rule = .%, tag = %, content = %, untagged = %, tags = string.[%] }", style.rule, style.as_number, style.variant_rule, jai_quote(style.tag), jai_quote(style.content), style.untagged, builder_to_string(*tags,, temp));
}

is_json_value :: (info: *Type_Info) -> bool {
    return info == type_info(Json_Value);
}

// A Json_Field(T): the presence and the value (see module.jai).
is_maybe :: (info: *Type_Info) -> bool {
    if info.type != .STRUCT return false;

    struct_info := cast(*Type_Info_Struct) info;

    if !begins_with(struct_info.name, "Json_Field") || struct_info.members.count != 2 return false;

    return struct_info.members[0].name == "state" && struct_info.members[0].type == type_info(Json_Presence) && struct_info.members[1].name == "value";
}

maybe_value :: (info: *Type_Info) -> *Type_Info {
    return (cast(*Type_Info_Struct) info).members[1].type;
}

// ---- analysis hooks ----

FORMAT_NAME :: "Json";

// What a member says that only Json has: how its enums and variants are written, and the procedures
// that code it by hand.
Json_Leaf :: struct {
    with: string;
    style: Enum_Style;
}

Json_Plan :: struct {
    transparent: bool;
}

Leaf :: Leaf_Of(Json_Leaf, Json_Plan);
Plan :: Plan_Of(Json_Leaf, Json_Plan);

HOOKS :: Hooks(Json_Leaf, Json_Plan).{
    syntax = .{ note = "json", list_options = string.["tags"] },
    key_noun = "name",
    key_example = "userId",
    member_options = "rename=, alias=, rename_all=, skip, skip_serializing, skip_deserializing, skip_serializing_if=, default, flatten, with=, as_number, tag=, content=, untagged and tags=",
    struct_options = "rename_all=, default, deny_unknown_fields and transparent",
    read_option = json_read_option,
    finish_leaf = json_finish_leaf,
    read_struct_option = json_read_struct_option,
    can_flatten = json_can_flatten,
    check_plan = json_check_plan,
};

json_read_option :: (plan: *Plan, leaf: *Leaf, member: *Type_Info_Struct_Member, option: Option) -> bool, bool {
    name := option.name;

    if name == "rename_all" {
        rule, valid := parse_rule(option.value);

        if !valid {
            complain(plan.type_name, member.name, tprint("unknown rename rule `%`. The rules are lowercase, UPPERCASE, camelCase, PascalCase, snake_case, SCREAMING_SNAKE_CASE, kebab-case and SCREAMING-KEBAB-CASE", option.value));

            return true, false;
        }

        leaf.style.rule = rule;
    } else if name == "with" {
        if !option.has_value || !option.value.count {
            complain(plan.type_name, member.name, "`with=` needs a name; the struct must declare `<name>_encode` and `<name>_decode`");

            return true, false;
        }

        leaf.with = copy_string(option.value,, temp);
    } else if name == "as_number" {
        leaf.style.as_number = true;
    } else if name == "tag" || name == "content" {
        if !option.has_value || !option.value.count {
            complain(plan.type_name, member.name, tprint("`%=` needs a key name, as in `@json(tag=kind)`", name));

            return true, false;
        }

        if name == "tag" leaf.style.tag = copy_string(option.value,, temp);
        else leaf.style.content = copy_string(option.value,, temp);
    } else if name == "untagged" {
        leaf.style.untagged = true;
    } else if name == "tags" {
        if !option.has_value || !option.value.count {
            complain(plan.type_name, member.name, "`tags=` needs the tag of each case, as in `@json(tags=circle,rect)`");

            return true, false;
        }

        ok := true;
        names: [..] string;
        rest := option.value;

        while true {
            found, piece, after := split_from_left(rest, #char ",");

            if !found piece = rest;

            piece = trim(piece);

            if !piece.count {
                complain(plan.type_name, member.name, "`tags=` has an empty tag name");
                ok = false;
            }

            array_add(*names, copy_string(piece,, temp));

            if !found break;

            rest = after;
        }

        leaf.style.tags = names;

        return true, ok;
    } else {
        return false, false;
    }

    return true, true;
}

json_finish_leaf :: (plan: *Plan, leaf: *Leaf, member: *Type_Info_Struct_Member, struct_rule: Rename_Rule) -> bool {
    ok := check_variant_notes(plan, member, leaf.style);

    leaf.style.variant_rule = ifx leaf.style.rule != .NONE then leaf.style.rule else struct_rule;

    // A missing key is a state of a Json_Field, not an error.
    if is_maybe(member.type) leaf.optional = true;

    return ok;
}

json_read_struct_option :: (plan: *Plan, option: Option, top: bool) -> bool {
    if option.name != "transparent" return false;

    if top plan.transparent = true;

    return true;
}

json_can_flatten :: (info: *Type_Info) -> bool {
    return !is_json_value(info) && !is_hash_table(info) && !is_maybe(info) && !is_variant(info);
}

json_check_plan :: (plan: *Plan) {
    if !plan.transparent return;

    active := 0;
    for plan.leaves if !it.skip_serializing || !it.skip_deserializing active += 1;

    if active != 1 || plan.leaves.count != 1 {
        complain(plan.type_name, "", "`transparent` needs a struct with exactly one field");
        plan.ok = false;
    }
}

analyze :: (T: Type) -> Plan {
    return analyze_info(cast(*Type_Info_Struct) type_info(T), Json_Leaf, Json_Plan, HOOKS);
}

// ---- source text helpers ----

// The text a key or name has once it is a JSON string, as Jai source.
json_literal :: (text: string) -> string {
    builder: String_Builder;
    append_json_string(*builder, text);

    return jai_quote(builder_to_string(*builder,, temp));
}

owner_type :: (base: string, owner: string) -> string {
    if !owner.count return "T";

    return tprint("type_of(%.%)", base, owner);
}

// ---- encoding ----

// Whether writing a value of type `info` can follow further pointers, views or tables.
json_can_reach :: (info: *Type_Info) -> bool {
    return info.type == .STRUCT || info.type == .ARRAY || info.type == .POINTER || info.type == .VARIANT;
}

emit_encode :: (g: *Gen, value: string, info: *Type_Info, style: Enum_Style) {
    out := *g.out;

    if info.type == {
        case .INTEGER;
            integer := cast(*Type_Info_Integer) info;

            if info.runtime_size > 8 {
                fail(g, "128-bit integers are not supported");

                return;
            }

            if integer.signed print(out, "json_write_int(w, cast(s64) %);\n", value);
            else print(out, "json_write_uint(w, cast(u64) %);\n", value);
        case .FLOAT;
            if info.runtime_size == 4 print(out, "json_write_float32(w, %);\n", value);
            else if info.runtime_size == 8 print(out, "json_write_float64(w, %);\n", value);
            else fail(g, "only float32 and float64 are supported");
        case .BOOL;
            print(out, "json_write_bool(w, %);\n", value);
        case .STRING;
            print(out, "json_write_string(w, %);\n", value);
        case .ENUM;
            emit_encode_enum(g, value, cast(*Type_Info_Enum) info, style);
        case .POINTER;
            pointee := (cast(*Type_Info_Pointer) info).pointer_to;

            if pointee.type == .VOID {
                fail(g, "a `*void` cannot be encoded");

                return;
            }

            id := next_id(g);

            print(out, "{\npointer_% := %;\nif !pointer_% json_write_null(w);\nelse {\n", id, value, id);

            nests := json_can_reach(pointee);

            if nests print(out, "link_% := Json_Link.{ cast(*void) pointer_%, type_of(pointer_%.*), 1, null, null, 0 };\nif json_follow(w, *link_%) {\n", id, id, id, id);

            emit_encode(g, tprint("pointer_%.*", id), pointee, style);

            if nests print(out, "json_unfollow(w, *link_%);\n}\n", id);

            append(out, "}\n}\n");
        case .ARRAY;
            array := cast(*Type_Info_Array) info;
            id := next_id(g);

            // Only a view's or a resizable array's elements can lie behind the value itself.
            follows := array.array_type != .FIXED && json_can_reach(array.element_type);

            if follows print(out, "{\nlink_% := Json_Link.{ cast(*void) %.data, type_of(%), %.count, null, null, 0 };\nif json_follow(w, *link_%) ", id, value, value, value, id);

            print(out, "{\njson_begin_array(w);\nfirst_% := true;\nfor index_%: 0..%.count - 1 {\njson_item(w, *first_%);\n", id, id, value, id);
            emit_encode(g, tprint("%[index_%]", value, id), array.element_type, style);
            print(out, "}\njson_end_array(w, first_%);\n", id);

            if follows print(out, "json_unfollow(w, *link_%);\n}\n}\n", id);
            else append(out, "}\n");
        case .STRUCT;
            if is_json_value(info) {
                print(out, "json_write_value(w, %);\n", address_of(value));
            } else if is_maybe(info) {
                print(out, "if %.state == .SET {\n", value);
                emit_encode(g, tprint("%.value", value), maybe_value(info), style);
                print(out, "} else json_write_null(w);\n");
            } else if is_variant(info) {
                check_variant(g, info, style);

                if !g.ok return;

                print(out, "json_encode_styled(w, %, %);\n", address_of(value), style_literal(style));
            } else if is_hash_table(info) {
                key, element := hash_table_types(info);

                if key.type != .STRING {
                    fail(g, "a Hash_Table must have string keys to be encoded as an object");

                    return;
                }

                id := next_id(g);

                follows := json_can_reach(element);

                if follows print(out, "{\nlink_% := Json_Link.{ cast(*void) %, type_of(%), 1, null, null, 0 };\nif json_follow(w, *link_%) ", id, address_of(value), value, id);

                print(out, "{\njson_begin_object(w);\nfirst_% := true;\nfor entry_%, key_%: % {\njson_key_dynamic(w, *first_%, key_%);\n", id, id, id, value, id, id);
                emit_encode(g, tprint("entry_%", id), element, style);
                print(out, "}\njson_end_object(w, first_%);\n", id);

                if follows print(out, "json_unfollow(w, *link_%);\n}\n}\n", id);
                else append(out, "}\n");
            } else {
                print(out, "json_encode(w, %);\n", address_of(value));
            }
        case;
            fail(g, tprint("cannot encode %", type_label(info)));
    }
}

emit_encode_enum :: (g: *Gen, value: string, info: *Type_Info_Enum, style: Enum_Style) {
    out := *g.out;
    signed := info.internal_type.signed;
    flags := (info.enum_type_flags & .FLAGS) != 0;

    if style.as_number || flags {
        if signed print(out, "json_write_int(w, cast(s64) %);\n", value);
        else print(out, "json_write_uint(w, cast(u64) %);\n", value);

        return;
    }

    id := next_id(g);

    print(out, "{\nnumber_% := cast(s64) %;\nif number_% == {\n", id, value, id);

    seen: [..] s64;

    for name: info.names {
        number := info.values[it_index];
        duplicate := false;

        for seen if it == number duplicate = true;

        if duplicate continue;

        array_add(*seen, number);

        print(out, "case %;\njson_write_raw(w, %);\n", number, json_literal(apply_rule(name, style.rule)));
    }

    print(out, "case;\njson_write_int(w, number_%);\n}\n}\n", id);
}

skip_condition :: (g: *Gen, leaf: *Leaf, value: string) -> string {
    info := leaf.info;

    if leaf.skip_if == "empty" {
        if info.type == .STRING return tprint("%.count == 0", value);
        if info.type == .ARRAY return tprint("%.count == 0", value);
        if is_hash_table(info) return tprint("%.count == 0", value);

        fail(g, "`skip_serializing_if=empty` needs a string, an array or a Hash_Table");

        return "false";
    }

    if leaf.skip_if == "zero" {
        if info.type == .INTEGER || info.type == .FLOAT return tprint("% == 0", value);
        if info.type == .BOOL return tprint("!%", value);
        if info.type == .ENUM return tprint("cast(s64) % == 0", value);

        fail(g, "`skip_serializing_if=zero` needs a number, a bool or an enum");

        return "false";
    }

    if info.type == .POINTER return tprint("% == null", value);
    if is_json_value(info) return tprint("%.kind == .NULL", value);

    fail(g, "`skip_serializing_if=null` needs a pointer or a Json_Value");

    return "false";
}

// The condition that `key` equals `text`: a length test, then whole words compared against
// constants built here, so no bytes are walked at run time. The words are in the byte order the
// target loads them in.
BIG_ENDIAN :: ARCHITECTURE == .S390X || ARCHITECTURE == .POWERPC64;

key_match :: (text: string, key := "key") -> string {
    builder: String_Builder;

    print(*builder, "%.count == %", key, text.count);

    at := 0;

    while at < text.count {
        step := 1;

        if text.count - at >= 8 step = 8;
        else if text.count - at >= 4 step = 4;
        else if text.count - at >= 2 step = 2;

        word: u64 = 0;

        for 0..step - 1 {
            place := ifx BIG_ENDIAN then step - 1 - it else it;

            word |= (cast(u64) text[at + it]) << (8 * place);
        }

        print(*builder, " && json_load%(%.data + %) == %", step * 8, key, at, word);

        at += step;
    }

    return builder_to_string(*builder,, temp);
}

// `tag_key` is the key of an internally tagged variant, which the encoder writes first.
generate_encoder :: (T: Type, tag_key := "", style := Enum_Style.{}) -> string {
    g: Gen;
    info := type_info(T);

    if info.type != .STRUCT || is_json_value(info) || is_hash_table(info) || is_maybe(info) || is_variant(info) {
        g.type_name = tprint("%", T);

        if is_variant(info) emit_encode_variant(*g, "value.*", info, style);
        else emit_encode(*g, "value.*", info, style);

        if !g.ok return "";

        return builder_to_string(*g.out,, temp);
    }

    plan := analyze(T);

    g.type_name = plan.type_name;

    if !plan.ok return "";

    if tag_key.count && !check_tagged_plan(*plan, tag_key) return "";

    if plan.transparent {
        leaf := *plan.leaves[0];

        g.field = leaf.member;
        emit_leaf_encode(*g, leaf);

        if !g.ok return "";

        return builder_to_string(*g.out,, temp);
    }

    print(*g.out, "json_begin_object(w);\nfirst := true;\n");

    if tag_key.count print(*g.out, "json_key_dynamic(w, *first, tag_key);\njson_write_string(w, tag);\n");

    for *leaf: plan.leaves {
        if leaf.skip_serializing continue;

        g.field = leaf.member;
        value := tprint("value.%", leaf.path);

        if leaf.skip_if.count print(*g.out, "if !(%) {\n", skip_condition(*g, leaf, value));
        else if is_maybe(leaf.info) print(*g.out, "if %.state != .MISSING {\n", value);
        else print(*g.out, "{\n");

        // The separator, quotes and colon of compact output are one constant each.
        quoted: String_Builder;

        append_json_string(*quoted, leaf.key);
        quoted_key := builder_to_string(*quoted,, temp);

        print(*g.out, "json_key_fixed(w, *first, %, %, %);\n", jai_quote(quoted_key), jai_quote(tprint("%:", quoted_key)), jai_quote(tprint(",%:", quoted_key)));
        emit_leaf_encode(*g, leaf);
        print(*g.out, "}\n");
    }

    print(*g.out, "json_end_object(w, first);\n");

    if !g.ok return "";

    return builder_to_string(*g.out,, temp);
}

emit_leaf_encode :: (g: *Gen, leaf: *Leaf) {
    value := tprint("value.%", leaf.path);

    if leaf.with.count {
        print(*g.out, "%.%_encode(w, %);\n", owner_type("value", leaf.owner), leaf.with, address_of(value));

        return;
    }

    emit_encode(g, value, leaf.info, leaf.style);
}

// ---- freeing ----
//
// The code that releases what a decoder allocated: strings, arrays, pointers, tables and nested
// structs. It serves two callers. A decoder that fails frees what it had stored so far (it knows
// those values are its own, so it frees against zero). The public `free_json` frees a finished
// value and compares each field with the type's default value first, so a field that kept a
// default such as `name := "guest"` is left alone. A decoder writes into a value that may already
// hold what an enclosing struct declared, so it compares with a copy taken before it wrote.

// Writes the statements that free what `target` owns and reset it (see `emit_free_value`).
emit_free :: (g: *Gen, out: *String_Builder, target: string, info: *Type_Info, default: string) {
    emit_free_value(g, out, target, info, default, emit_free_struct);
}

emit_free_struct :: (g: *Gen, out: *String_Builder, target: string, info: *Type_Info, default: string) {
    if is_json_value(info) {
        if default.count {
            // A declared tree is its literals: only one that was replaced is released.
            print(out, "if %.text.data != (%).text.data || %.items.data != (%).items.data || %.members.data != (%).members.data free_json(%);\n", target, default, target, default, target, default, address_of(target));
            print(out, "% = %;\n", target, default);
        } else {
            print(out, "free_json(%);\n", address_of(target));
        }
    } else if is_variant(info) {
        emit_free_variant(g, out, target, info, default);
    } else if is_maybe(info) {
        inner := maybe_value(info);

        if owns_memory(inner) {
            print(out, "if %.state == .SET {\n", target);
            emit_free(g, out, tprint("%.value", target), inner, ifx default.count then tprint("(%).value", default) else "");
            print(out, "}\n");
        }

        if default.count print(out, "%.state = (%).state;\n", target, default);
        else print(out, "%.state = .MISSING;\n", target);
    } else if is_hash_table(info) {
        emit_free_table(g, out, target, info, emit_free_struct);
    } else {
        emit_free_fields(g, out, target, default, "free_json_fields");
    }
}

// The body of free_json_fields for T: `value` is what to free, `defaults` a default T.
generate_freer :: (T: Type) -> string {
    g: Gen;
    info := type_info(T);

    if info.type != .STRUCT || is_json_value(info) || is_hash_table(info) || is_maybe(info) || is_variant(info) {
        g.type_name = tprint("%", T);
        emit_free(*g, *g.out, "value.*", info, "defaults.*");

        return builder_to_string(*g.out,, temp);
    }

    plan := analyze(T);

    g.type_name = plan.type_name;

    if !plan.ok return "";

    // Fields with a `with=` handler belong to the handler, which allocated them.
    for *leaf: plan.leaves {
        if leaf.skip_deserializing || leaf.with.count || !owns_memory(leaf.info) continue;

        emit_free(*g, *g.out, tprint("value.%", leaf.path), leaf.info, tprint("defaults.%", leaf.path));
    }

    return builder_to_string(*g.out,, temp);
}

// ---- decoding ----
//
// A decoder that fails frees everything it allocated before it reports the failure, so a failed
// json_decode leaves nothing behind (the value it was reading into is then unspecified).

emit_decode :: (g: *Gen, target: string, info: *Type_Info, style: Enum_Style, on_fail: string) {
    out := *g.out;

    if info.type == {
        case .INTEGER;
            integer := cast(*Type_Info_Integer) info;
            size := info.runtime_size;

            if size > 8 {
                fail(g, "128-bit integers are not supported");

                return;
            }

            id := next_id(g);

            if integer.signed {
                low, high := signed_limits(size);

                print(out, "{\nnumber_%: s64;\nif !json_read_signed(r, *number_%, %, %, \"%\") { % }\n% = cast,no_check(type_of(%)) number_%;\n}\n", id, id, number_text(low), number_text(high), type_label_text(info), on_fail, target, target, id);
            } else {
                print(out, "{\nnumber_%: u64;\nif !json_read_unsigned(r, *number_%, %, \"%\") { % }\n% = cast,no_check(type_of(%)) number_%;\n}\n", id, id, unsigned_limit_text(size), type_label_text(info), on_fail, target, target, id);
            }
        case .FLOAT;
            if info.runtime_size == 4 print(out, "if !json_read_float32(r, %) { % }\n", address_of(target), on_fail);
            else if info.runtime_size == 8 print(out, "if !json_read_float64(r, %) { % }\n", address_of(target), on_fail);
            else fail(g, "only float32 and float64 are supported");
        case .BOOL;
            id := next_id(g);

            print(out, "{\nflag_%, ok_% := json_read_bool(r);\nif !ok_% { % }\n% = flag_%;\n}\n", id, id, id, on_fail, target, id);
        case .STRING;
            id := next_id(g);

            print(out, "{\ntext_%, ok_% := json_read_string(r);\nif !ok_% { % }\n% = text_%;\n}\n", id, id, id, on_fail, target, id);
        case .ENUM;
            emit_decode_enum(g, target, cast(*Type_Info_Enum) info, style, on_fail);
        case .POINTER;
            pointee := (cast(*Type_Info_Pointer) info).pointer_to;

            if pointee.type == .VOID {
                fail(g, "a `*void` cannot be decoded");

                return;
            }

            print(out, "if json_next_is_null(r) {\nif !json_read_null(r) { % }\n% = null;\n} else {\n% = New(type_of(%.*));\n", on_fail, target, target, target);
            emit_decode(g, tprint("%.*", target), pointee, style, tprint("free(cast(*void) %); % = null; %", target, target, on_fail));
            print(out, "}\n");
        case .ARRAY;
            emit_decode_array(g, target, cast(*Type_Info_Array) info, style, on_fail);
        case .STRUCT;
            if is_json_value(info) {
                print(out, "if !json_read_value(r, %) { free_json(%); % }\n", address_of(target), address_of(target), on_fail);
            } else if is_variant(info) {
                // The procedure reports a bad note without this field's name, so check them here.
                check_variant(g, info, style);

                if !g.ok return;

                print(out, "if !json_decode_styled(r, %, %) { % }\n", address_of(target), style_literal(style), on_fail);
            } else if is_maybe(info) {
                print(out, "if json_next_is_null(r) {\nif !json_read_null(r) { % }\n%.state = .NULL;\n} else {\n", on_fail, target);
                emit_decode(g, tprint("%.value", target), maybe_value(info), style, on_fail);
                print(out, "%.state = .SET;\n}\n", target);
            } else if is_hash_table(info) {
                emit_decode_table(g, target, info, style, on_fail);
            } else {
                print(out, "if !json_decode(r, %) { % }\n", address_of(target), on_fail);
            }
        case;
            fail(g, tprint("cannot decode %", type_label(info)));
    }
}

type_label_text :: (info: *Type_Info) -> string {
    if info.type == .INTEGER {
        integer := cast(*Type_Info_Integer) info;

        return tprint("%int%", ifx integer.signed then "s" else "u", info.runtime_size * 8);
    }

    return "that type";
}

emit_decode_enum :: (g: *Gen, target: string, info: *Type_Info_Enum, style: Enum_Style, on_fail: string) {
    out := *g.out;
    signed := info.internal_type.signed;
    flags := (info.enum_type_flags & .FLAGS) != 0;
    size := info.internal_type.runtime_size;
    id := next_id(g);

    if style.as_number || flags {
        if signed {
            low, high := signed_limits(size);

            print(out, "{\nnumber_%: s64;\nif !json_read_signed(r, *number_%, %, %, \"%\") { % }\n", id, id, number_text(low), number_text(high), info.name, on_fail);
        } else {
            print(out, "{\nnumber_%: u64;\nif !json_read_unsigned(r, *number_%, %, \"%\") { % }\n", id, id, unsigned_limit_text(size), info.name, on_fail);
        }

        if !flags {
            print(out, "if ");

            for value: info.values {
                if it_index print(out, " && ");
                print(out, "number_% != %", id, value);
            }

            if !info.values.count print(out, "true");

            print(out, " { json_fail(r, .INVALID_VALUE, tprint(\"% is not a value of `%`\", number_%)); % }\n", "%", info.name, id, on_fail);
        }

        print(out, "% = cast,no_check(type_of(%)) number_%;\n}\n", target, target, id);

        return;
    }

    print(out, "{\njson_peek(r);\nstart_% := r.pos;\nname_%, ok_% := json_read_name(r);\nif !ok_% { % }\n", id, id, id, id, on_fail);

    for name: info.names {
        print(out, "%if name_% == % { % = cast,no_check(type_of(%)) %; }\n", ifx it_index then "else " else "", id, jai_quote(apply_rule(name, style.rule)), target, target, info.values[it_index]);
        if it_index == info.names.count - 1 print(out, "else ");
    }

    choices: String_Builder;

    for name: info.names {
        if it_index append(*choices, ", ");
        append(*choices, apply_rule(name, style.rule));
    }

    print(out, "{\njson_fail_at(r, .INVALID_VALUE, tprint(\"unknown variant `%`, expected one of: %\", name_%), start_%);\n% }\n}\n", "%", builder_to_string(*choices,, temp), id, id, on_fail);
}

emit_decode_array :: (g: *Gen, target: string, array: *Type_Info_Array, style: Enum_Style, on_fail: string) {
    out := *g.out;
    id := next_id(g);

    // What a failure inside the array releases: the elements read so far and their storage.
    cleanup: String_Builder;

    // A fixed array is decoded in place, over what it held before: only the elements read so far
    // are released, back to that.
    before := "";

    if array.array_type == .FIXED {
        if owns_memory(array.element_type) before = tprint("before_%", id);

        emit_free_elements(g, *cleanup, target, array.element_type, emit_free_struct, before, tprint("index_%", id));
    } else if array.array_type == .VIEW {
        emit_free_elements(g, *cleanup, tprint("list_%", id), array.element_type, emit_free_struct);
        print(*cleanup, "array_reset(*list_%);\n", id);
    } else {
        emit_free_elements(g, *cleanup, target, array.element_type, emit_free_struct);
        print(*cleanup, "array_reset(%);\n", address_of(target));
    }

    fail := tprint("% %", builder_to_string(*cleanup,, temp), on_fail);
    element_fail := tprint("json_path_index(r, index_%); %", id, fail);

    if array.array_type == .VIEW print(out, "{\nlist_%: [..] type_of(%[0]);\n", id, target);
    else print(out, "{\n");

    if before.count print(out, "% := %;\n", before, target);

    print(out, "first_% := true;\nindex_% := 0;\nif !json_begin_array(r) { % }\n", id, id, fail);

    if array.array_type == .FIXED {
        print(out, "while true {\nstatus_% := json_array_next(r, *first_%);\nif status_% == .ERROR { % }\nif status_% == .END break;\n", id, id, id, fail, id);
        print(out, "if index_% >= % { json_fail(r, .TYPE, \"too many elements: expected %\"); % }\n", id, array.array_count, array.array_count, fail);
        emit_decode(g, tprint("%[index_%]", target, id), array.element_type, style, element_fail);
        print(out, "index_% += 1;\n}\n", id);
        print(out, "if index_% != % { json_fail(r, .TYPE, \"too few elements: expected %\"); % }\n}\n", id, array.array_count, array.array_count, fail);

        return;
    }

    list := target;

    if array.array_type == .VIEW {
        list = tprint("list_%", id);
    } else {
        print(out, "%.count = 0;\n", target);
    }

    print(out, "while true {\nstatus_% := json_array_next(r, *first_%);\nif status_% == .ERROR { % }\nif status_% == .END break;\n", id, id, id, fail, id);
    print(out, "item_%: type_of(%[0]);\n", id, target);
    emit_decode(g, tprint("item_%", id), array.element_type, style, element_fail);
    print(out, "array_add(*%, item_%);\nindex_% += 1;\n}\n", list, id, id);

    if array.array_type == .VIEW print(out, "%.data = list_%.data;\n%.count = list_%.count;\n", target, id, target, id);

    print(out, "}\n");
}

emit_decode_table :: (g: *Gen, target: string, info: *Type_Info, style: Enum_Style, on_fail: string) {
    out := *g.out;
    key, element := hash_table_types(info);

    if key.type != .STRING {
        fail(g, "a Hash_Table must have string keys to be decoded from an object");

        return;
    }

    id := next_id(g);

    // What a failure releases: the entries stored so far and the table's storage.
    cleanup: String_Builder;

    emit_free(g, *cleanup, target, info, "");

    fail := tprint("% %", builder_to_string(*cleanup,, temp), on_fail);
    element_fail := tprint("json_path_key(r, copy_string(key_%,, temp)); %", id, fail);

    print(out, "{\nfirst_% := true;\nif !json_begin_object(r) { % }\n", id, on_fail);
    print(out, "while true {\nkey_%, status_% := json_object_next(r, *first_%);\nif status_% == .ERROR { % }\nif status_% == .END break;\n", id, id, id, id, fail, id);
    // A key with escapes is in the reader's scratch space, which reading the value uses again.
    print(out, "if key_%.data == r.scratch.data key_% = copy_string(key_%,, temp);\n", id, id, id);
    print(out, "item_%: type_of(%.entries[0].value);\n", id, target);
    emit_decode(g, tprint("item_%", id), element, style, element_fail);

    // A repeated key replaces the earlier value, which is released.
    print(out, "existing_% := table_find_pointer(%, key_%);\nif existing_% {\n", id, address_of(target), id, id);
    emit_free(g, out, tprint("existing_%.*", id), element, "");
    print(out, "existing_%.* = item_%;\n} else table_add(%, json_keep_key(r, key_%), item_%);\n}\n}\n", id, id, address_of(target), id, id);
}

// `tag_key` is the key of an internally tagged variant, which the decoder skips: the variant has
// read it already.
generate_decoder :: (T: Type, tag_key := "", style := Enum_Style.{}) -> string {
    g: Gen;
    info := type_info(T);

    if info.type != .STRUCT || is_json_value(info) || is_hash_table(info) || is_maybe(info) || is_variant(info) {
        g.type_name = tprint("%", T);

        // A variant is a procedure of its own, so that each place it appears calls it and does not
        // repeat its cases.
        if is_variant(info) emit_decode_variant(*g, "out.*", info, style, "return false;");
        else emit_decode(*g, "out.*", info, style, "return false;");

        print(*g.out, "return true;\n");

        if !g.ok return "return false;";

        return builder_to_string(*g.out,, temp);
    }

    plan := analyze(T);

    g.type_name = plan.type_name;

    if !plan.ok return "return false;";

    if tag_key.count && !check_tagged_plan(*plan, tag_key) return "return false;";

    if plan.transparent {
        leaf := *plan.leaves[0];

        g.field = leaf.member;
        emit_leaf_decode(*g, leaf, "return false;");
        print(*g.out, "return true;\n");

        if !g.ok return "return false;";

        return builder_to_string(*g.out,, temp);
    }

    out := *g.out;
    count := plan.leaves.count;

    print(out, "if !json_begin_object(r) return false;\n");

    // seen[i]: 0 not read, 1 being read, 2 read. A failure releases the fields that were read.
    cleanup: String_Builder;

    for *leaf: plan.leaves {
        if leaf.skip_deserializing || leaf.with.count || !owns_memory(leaf.info) continue;

        print(*cleanup, "if seen[%] == 2 {\n", it_index);
        emit_free(*g, *cleanup, tprint("out.%", leaf.path), leaf.info, tprint("before.%", leaf.path));
        print(*cleanup, "}\n");
    }

    cleaned := builder_to_string(*cleanup,, temp);

    if count print(out, "seen: [%] u8;\n", count);
    // One procedure, not a copy of the cleanup at every `return false`.
    if tag_key.count print(out, "tagged := false;\n");
    if cleaned.count print(out, "cleanup :: (out: *T, before: *T, seen: [] u8) {\n%}\nbefore := out.*;\ndone := false;\ndefer if !done cleanup(out, *before, seen);\n", cleaned);

    print(out, "first := true;\nwhile true {\nkey, status := json_object_next(r, *first);\nif status == .ERROR return false;\nif status == .END break;\n");

    chain := false;

    // The variant has read the tag already; only that there is one of it is left to check.
    if tag_key.count {
        print(out, "if % { if !json_pass_tag(r, *tagged, key) return false; }\n", key_match(tag_key));
        chain = true;
    }

    for *leaf: plan.leaves {
        if leaf.skip_deserializing continue;

        g.field = leaf.member;

        print(out, "%if % ", ifx chain then "else " else "", key_match(leaf.key));
        for alias: leaf.aliases print(out, "|| (%) ", key_match(alias));

        print(out, "{\n");
        // A repeated key fails, or with duplicate_keys = .LAST releases the earlier value.
        print(out, "if seen[%] != 0 {\nif !r.duplicate_last { json_duplicate_field(r, key); return false; }\n", it_index);

        if !leaf.with.count && owns_memory(leaf.info) emit_free(*g, out, tprint("out.%", leaf.path), leaf.info, tprint("before.%", leaf.path));

        print(out, "}\nseen[%] = 1;\n", it_index);

        emit_leaf_decode(*g, leaf, tprint("{ json_path_key(r, %); return false; }", jai_quote(leaf.key)));

        print(out, "seen[%] = 2;\n}\n", it_index);
        chain = true;
    }

    unknown := ifx plan.deny_unknown then "{ json_unknown_field(r, key); return false; }" else "if r.deny_unknown { json_unknown_field(r, key); return false; } else if !json_skip_value(r) return false;";

    if chain print(out, "else { % }\n", unknown);
    else print(out, "%\n", unknown);

    print(out, "}\n");

    for *leaf: plan.leaves {
        if leaf.skip_deserializing || leaf.optional continue;

        print(out, "if seen[%] == 0 && !r.missing_default { json_missing_field(r, %); return false; }\n", it_index, jai_quote(leaf.key));
    }

    if cleaned.count print(out, "done = true;\n");

    print(out, "return true;\n");

    if !g.ok return "return false;";

    return builder_to_string(*g.out,, temp);
}

emit_leaf_decode :: (g: *Gen, leaf: *Leaf, on_fail: string) {
    target := tprint("out.%", leaf.path);

    if leaf.with.count {
        print(*g.out, "if !%.%_decode(r, %) { % }\n", owner_type("out", leaf.owner), leaf.with, address_of(target), on_fail);

        return;
    }

    emit_decode(g, target, leaf.info, leaf.style, on_fail);
}
