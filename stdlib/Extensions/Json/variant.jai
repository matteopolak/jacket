// Variants in JSON: how Extensions/Variant's tagged unions are encoded and decoded, and the small
// run-time helpers the generated decoders call. The forms, as serde calls them:
//
// ```
// externally tagged   {"Circle": {"r": 1}}                  the default, unless every case is a scalar
// internally tagged   {"kind": "Circle", "r": 1}            @Json(tag="kind"), every case a struct
// adjacently tagged   {"t": "Circle", "c": {"r": 1}}        @Json(tag="t", content="c")
// untagged            {"r": 1}                              @Json(untagged); the default for scalar cases
// ```
//
// `@Json(tags("circle", "rect"))` names the tags instead of using the case types' names.
//
// A `void` case has no payload. It is `null` when the variant is untagged and the tag alone
// otherwise: `"none"`, `{"kind": "none"}`, `{"t": "none"}`. Decoding also takes `null` for it in
// every form, and a variant without a `void` case rejects `null`.

#scope_module

Variant_Lib :: #import "Extensions/Variant";

// Where the temporaries inside the attempt procedures of an untagged variant are numbered from, apart
// from the numbering of the procedure around them.
ATTEMPT_IDS :: 1000;
ATTEMPT_IDS_PER_CASE :: 50;

Variant_Mode :: enum u8 {
    EXTERNAL;
    INTERNAL;
    ADJACENT;
    UNTAGGED;
}

is_variant :: (info: *Type_Info) -> bool {
    return Variant_Lib.is_variant_type(info);
}

variant_cases :: (info: *Type_Info) -> [] *Type_Info {
    return Variant_Lib.variant_case_infos(info);
}

// The tag case `k` gets by default: its field name, without the `_` a built-in type's case ends in.
case_tag :: (info: *Type_Info, k: int) -> string {
    name := Variant_Lib.variant_case_names(info)[k];

    if name.count > 1 && name[name.count - 1] == #char "_" name.count -= 1;

    return name;
}

// Whether two cases have the same type, so that only a tag can tell them apart.
shares_a_type :: (cases: [] *Type_Info) -> bool {
    for a, i: cases for j : i + 1..cases.count - 1 if cases[j] == a return true;

    return false;
}

// A case's type as written, for messages. A variant inside a variant is spelled out from its own
// cases.
case_name :: (info: *Type_Info) -> string {
    if !is_variant(info) return tprint("%", cast(Type) info);

    builder: String_Builder;

    append(*builder, "Variant(");

    for variant_cases(info) {
        if it_index append(*builder, ", ");
        append(*builder, case_name(it));
    }

    append(*builder, ")");

    return builder_to_string(*builder,, temp);
}

// Whether a case has no payload.
is_void_case :: (info: *Type_Info) -> bool {
    return info.type == .VOID;
}

// The first `void` case, or -1.
first_void_case :: (cases: [] *Type_Info) -> int {
    for cases if is_void_case(it) return it_index;

    return -1;
}

// Whether a case is written as a bare number, string or bool, so that a variant of such cases can
// do without tags.
is_scalar_case :: (info: *Type_Info) -> bool {
    return info.type == .INTEGER || info.type == .FLOAT || info.type == .BOOL || info.type == .STRING || info.type == .ENUM;
}

// A struct that is written as an object of its fields (not a Json_Value, Hash_Table, Json_Field
// or Variant), which an internal tag can be added to.
is_plain_struct :: (info: *Type_Info) -> bool {
    return info.type == .STRUCT && !is_json_value(info) && !is_hash_table(info) && !is_maybe(info) && !is_variant(info);
}

// Whether a field's type has a Variant in it that a tagging note would reach: the type itself, or
// the element of an array, pointer, Json_Field or Hash_Table.
reaches_variant :: (info: *Type_Info) -> bool {
    if info.type == {
        case .ARRAY;
            return reaches_variant((cast(*Type_Info_Array) info).element_type);
        case .POINTER;
            return reaches_variant((cast(*Type_Info_Pointer) info).pointer_to);
        case .STRUCT;
            if is_variant(info) return true;
            if is_maybe(info) return reaches_variant(maybe_value(info));

            if is_hash_table(info) {
                _, element := hash_table_types(info);

                return reaches_variant(element);
            }
        case; // Other members deliberately do nothing.
    }

    return false;
}

// The notes on a field that say how a variant is tagged must agree with each other and name a
// field that has a variant.
check_variant_notes :: (plan: *Plan, member: *Type_Info_Struct_Member, style: Enum_Style) -> bool {
    named := style.tag.count > 0 || style.content.count > 0 || style.untagged || style.tags.count > 0;

    if !named return true;

    if !reaches_variant(member.type) {
        complain(plan.type_name, member.name, "`tag`, `content`, `untagged` and `tags` are for a field that holds a Variant");

        return false;
    }

    if style.untagged && (style.tag.count > 0 || style.content.count > 0) {
        complain(plan.type_name, member.name, "`untagged` cannot be combined with `tag` or `content`");

        return false;
    }

    if style.content.count > 0 && style.tag.count == 0 {
        complain(plan.type_name, member.name, "`content` needs `tag`, as in `@Json(tag=\"t\", content=\"c\")`");

        return false;
    }

    if style.content.count > 0 && style.content == style.tag {
        complain(plan.type_name, member.name, "`tag` and `content` must be different keys");

        return false;
    }

    return true;
}

// A struct that gets an internal tag must not use the tag's key itself and must be written as an
// object.
check_tagged_plan :: (plan: *Plan, tag_key: string) -> bool {
    ok := true;

    if plan.transparent {
        complain(plan.type_name, "", tprint("a `transparent` struct cannot be a case of a Variant tagged with `tag=%`", tag_key));

        return false;
    }

    for plan.leaves {
        clash := it.key == tag_key;

        for alias: it.aliases if alias == tag_key clash = true;

        if clash && !(it.skip_serializing && it.skip_deserializing) {
            complain(plan.type_name, it.member, tprint("the key `%` is also the tag of the Variant it is a case of", tag_key));
            ok = false;
        }
    }

    return ok;
}

// The style a case's payload is written in: its enums follow the field's rule, but the tagging
// notes were about the variant and do not go further down.
payload_style :: (style: Enum_Style) -> Enum_Style {
    inner := style;

    inner.tag = "";
    inner.content = "";
    inner.untagged = false;
    inner.tags = .[];

    return inner;
}

variant_mode :: (g: *Gen, cases: [] *Type_Info, style: Enum_Style) -> Variant_Mode {
    if style.untagged {
        if shares_a_type(cases) fail(g, "`untagged` cannot tell apart two cases of the same type. Drop `untagged` so each case is written with its tag");

        return .UNTAGGED;
    }

    if style.tag.count && style.content.count return .ADJACENT;

    if style.tag.count {
        for cases {
            if !is_void_case(it) && !is_plain_struct(it) {
                fail(g, tprint("`tag=%` needs every case to be a struct, and `%` is %. Use `tag=%,content=c` to tag a case that is not a struct", style.tag, case_name(it), type_label(it), style.tag));

                break;
            }
        }

        return .INTERNAL;
    }

    if shares_a_type(cases) return .EXTERNAL;

    for cases if !is_scalar_case(it) && !is_void_case(it) return .EXTERNAL;

    return .UNTAGGED;
}

variant_tags :: (g: *Gen, info: *Type_Info, cases: [] *Type_Info, style: Enum_Style) -> [..] string {
    tags: [..] string;

    if style.tags.count {
        if style.tags.count != cases.count {
            fail(g, tprint("`tags` must give one tag per case: it has % and the Variant has % cases", style.tags.count, cases.count));

            return tags;
        }

        for style.tags array_add(*tags, it);
    } else {
        for cases array_add(*tags, apply_rule(case_tag(info, it_index), style.variant_rule));
    }

    for tag, i: tags {
        for j: i + 1..tags.count - 1 {
            if tags[j] == tag {
                fail(g, tprint("the cases `%` and `%` are both tagged `%`. Give them `tags=` of their own", case_name(cases[i]), case_name(cases[j]), tag));

                return tags;
            }
        }
    }

    return tags;
}

// `a, b, c`, for the message of an unknown tag.
tag_list :: (tags: [] string) -> string {
    builder: String_Builder;

    for tags {
        if it_index append(*builder, ", ");
        append(*builder, it);
    }

    return builder_to_string(*builder,, temp);
}

// The pointer to case `k` of the variant `value` as a declaration: `name := cast(*Case) ...;`.
case_pointer :: (g: *Gen, name: string, value: string, k: int) -> string {
    return tprint("% := cast(*type_of(%).case_type_%) %.payload.data;\n", name, value, k, value);
}

// ---- encoding ----

emit_key :: (g: *Gen, first: string, key: string) {
    quoted: String_Builder;

    append_json_string(*quoted, key);
    quoted_key := builder_to_string(*quoted,, temp);

    print(*g.out, "json_key_fixed(w, *%, %, %, %);\n", first, jai_quote(quoted_key), jai_quote(tprint("%:", quoted_key)), jai_quote(tprint(",%:", quoted_key)));
}

// Reports the notes of a variant that do not fit it, in the context of the field they are on.
check_variant :: (g: *Gen, info: *Type_Info, style: Enum_Style) {
    cases := variant_cases(info);

    variant_mode(g, cases, style);
    variant_tags(g, info, cases, style);
}

emit_encode_variant :: (g: *Gen, value: string, info: *Type_Info, style: Enum_Style) {
    out := *g.out;
    cases := variant_cases(info);
    mode := variant_mode(g, cases, style);
    tags := variant_tags(g, info, cases, style);

    if !g.ok return;

    id := next_id(g);
    inner := payload_style(style);

    print(out, "{\n");

    for case_info, k: cases {
        pointer := tprint("case_%_%", id, k);
        first := tprint("first_%_%", id, k);

        print(out, "%if cast(s64) %.which == % {\n", ifx k then "else " else "", value, k);

        if is_void_case(case_info) {
            if mode == {
                case .UNTAGGED;
                    print(out, "json_write_null(w);\n");
                case .EXTERNAL;
                    print(out, "json_write_raw(w, %);\n", json_literal(tags[k]));
                case .INTERNAL; #through;
                case .ADJACENT;
                    print(out, "json_begin_object(w);\nfirst_%_% := true;\n", id, k);
                    emit_key(g, first, style.tag);
                    print(out, "json_write_raw(w, %);\n", json_literal(tags[k]));
                    print(out, "json_end_object(w, %);\n", first);
            }

            print(out, "}\n");

            continue;
        }

        append(out, case_pointer(g, pointer, value, k));

        if mode == {
            case .UNTAGGED;
                emit_encode(g, tprint("%.*", pointer), case_info, inner);
            case .EXTERNAL;
                print(out, "json_begin_object(w);\nfirst_%_% := true;\n", id, k);
                emit_key(g, first, tags[k]);
                emit_encode(g, tprint("%.*", pointer), case_info, inner);
                print(out, "json_end_object(w, %);\n", first);
            case .ADJACENT;
                print(out, "json_begin_object(w);\nfirst_%_% := true;\n", id, k);
                emit_key(g, first, style.tag);
                print(out, "json_write_raw(w, %);\n", json_literal(tags[k]));
                emit_key(g, first, style.content);
                emit_encode(g, tprint("%.*", pointer), case_info, inner);
                print(out, "json_end_object(w, %);\n", first);
            case .INTERNAL;
                print(out, "json_encode_tagged(w, %, %, %);\n", pointer, jai_quote(style.tag), jai_quote(tags[k]));
        }

        print(out, "}\n");
    }

    print(out, "else json_write_null(w);\n}\n");
}

// ---- freeing ----

emit_free_variant :: (g: *Gen, out: *String_Builder, target: string, info: *Type_Info, default: string) {
    cases := variant_cases(info);
    owning := false;

    for cases if owns_memory(it) owning = true;

    // A variant that still holds its declared default is not the decoder's to free.
    if default.count print(out, "if !json_variant_unchanged(%, %) {\n", address_of(target), address_of(default));
    else print(out, "{\n");

    if owning {
        id := next_id(g);

        for case_info, k: cases {
            if !owns_memory(case_info) continue;

            pointer := tprint("case_%_%", id, k);

            print(out, "if cast(s64) %.which == % {\n", target, k);
            append(out, case_pointer(g, pointer, target, k));
            emit_free(g, out, tprint("%.*", pointer), case_info, "");
            print(out, "}\n");
        }
    }

    print(out, "%.which = cast(type_of(%.which)) 0;\nmemset(%.payload.data, 0, %.payload.count);\n}\n", target, target, target, target);
}

// ---- decoding ----

// Reads the tag from the object ahead and goes back to its start: `which_N` is the case, or the
// statements in `on_fail` ran. Needs the object's keys to come in any order, so it looks before it
// reads.
emit_find_tag :: (g: *Gen, id: int, tag_key: string, tags: [] string, on_fail: string) {
    out := *g.out;

    print(out, "mark_% := json_mark(r);\n", id);
    print(out, "tag_%, found_%, ok_% := json_find_tag(r, %);\nif !ok_% { % }\n", id, id, id, jai_quote(tag_key), id, on_fail);
    print(out, "if !found_% { json_missing_field(r, %); % }\n", id, jai_quote(tag_key), on_fail);
    print(out, "which_% := -1;\n", id);

    for tags {
        print(out, "%if tag_% == % { which_% = %; }\n", ifx it_index then "else " else "", id, jai_quote(it), id, it_index);
    }

    print(out, "if which_% < 0 { json_fail_at(r, .UNKNOWN_VARIANT, tprint(\"unknown variant `%`, expected one of: %\", tag_%), r.key_start); % }\n", id, "%", tag_list(tags), id, on_fail);
    print(out, "json_rewind(r, mark_%);\n", id);
}

// Starts case `k` from its declared defaults and decodes it in place; on success the variant holds
// it. A `void` case is read as `null`.
emit_decode_case :: (g: *Gen, value: string, id: int, k: int, case_info: *Type_Info, style: Enum_Style, on_fail: string) {
    out := *g.out;
    slot := tprint("slot_%_%", id, k);

    if is_void_case(case_info) {
        print(out, "{\nif !json_read_null(r) { % }\n%.which = cast(type_of(%.which)) %;\n}\n", on_fail, value, value, k);

        return;
    }

    print(out, "{\n");
    append(out, case_pointer(g, slot, value, k));
    print(out, "init_%_%: type_of(%.*);\n%.* = init_%_%;\n", id, k, slot, slot, id, k);
    emit_decode(g, tprint("%.*", slot), case_info, style, on_fail);
    print(out, "%.which = cast(type_of(%.which)) %;\n}\n", value, value, k);
}

emit_decode_variant :: (g: *Gen, target: string, info: *Type_Info, style: Enum_Style, on_fail: string) {
    out := *g.out;
    cases := variant_cases(info);
    mode := variant_mode(g, cases, style);
    tags := variant_tags(g, info, cases, style);

    if !g.ok return;

    id := next_id(g);
    inner := payload_style(style);

    // Whatever the variant held before (its declared default) is replaced, not released.
    print(out, "{\n%.which = cast(type_of(%.which)) 0;\nmemset(%.payload.data, 0, %.payload.count);\n", target, target, target, target);

    // `null` is the `void` case, when there is one.
    void_case := first_void_case(cases);

    if void_case >= 0 {
        print(out, "if json_next_is_null(r) {\nif !json_read_null(r) { % }\n%.which = cast(type_of(%.which)) %;\n} else {\n", on_fail, target, target, void_case);
    } else {
        print(out, "{\n");
    }

    // What a failure after a case was read releases.
    cleanup: String_Builder;

    emit_free_variant(g, *cleanup, target, info, "");
    release := builder_to_string(*cleanup,, temp);
    fail := tprint("% %", release, on_fail);

    if mode == {
        case .UNTAGGED;
            emit_decode_untagged(g, target, id, cases, inner, on_fail);
        case .EXTERNAL;
            // A `void` case is written as its tag alone.
            if void_case >= 0 {
                print(out, "if json_next_is_string(r) {\nstart_% := r.pos;\nname_%, ok_% := json_read_name(r);\nif !ok_% { % }\nwhich_% := -1;\n", id, id, id, id, on_fail, id);

                voids: [..] string;

                for cases if is_void_case(it) array_add(*voids, tags[it_index]);

                for cases {
                    if !is_void_case(it) continue;

                    print(out, "if name_% == % { which_% = %; }\n", id, jai_quote(tags[it_index]), id, it_index);
                }

                print(out, "if which_% < 0 { json_fail_at(r, .UNKNOWN_VARIANT, tprint(\"unknown variant `%`, expected one of: %\", name_%), start_%); % }\n", id, "%", tag_list(voids), id, id, on_fail);

                for cases {
                    if !is_void_case(it) continue;

                    print(out, "if which_% == % { %.which = cast(type_of(%.which)) %; }\n", id, it_index, target, target, it_index);
                }

                print(out, "} else {\n");
            }

            print(out, "first_% := true;\nif !json_begin_object(r) { % }\n", id, on_fail);
            print(out, "key_%, status_% := json_object_next(r, *first_%);\nif status_% == .ERROR { % }\n", id, id, id, id, on_fail);
            print(out, "if status_% == .END { json_fail(r, .TYPE, \"expected an object with one key naming the variant\"); % }\n", id, on_fail);
            print(out, "which_% := -1;\n", id);

            for tags {
                print(out, "%if key_% == % { which_% = %; }\n", ifx it_index then "else " else "", id, jai_quote(it), id, it_index);
            }

            print(out, "if which_% < 0 { json_fail_at(r, .UNKNOWN_VARIANT, tprint(\"unknown variant `%`, expected one of: %\", key_%), r.key_start); % }\n", id, "%", tag_list(tags), id, on_fail);

            for case_info, k: cases {
                print(out, "if which_% == % {\n", id, k);
                emit_decode_case(g, target, id, k, case_info, inner, tprint("json_path_key(r, %); %", jai_quote(tags[k]), on_fail));
                print(out, "}\n");
            }

            print(out, "_, status2_% := json_object_next(r, *first_%);\nif status2_% == .ERROR { % }\n", id, id, id, fail);
            print(out, "if status2_% != .END { json_fail(r, .TYPE, \"expected an object with exactly one key naming the variant\"); % }\n", id, fail);

            if void_case >= 0 print(out, "}\n");
        case .INTERNAL;
            emit_find_tag(g, id, style.tag, tags, on_fail);

            for case_info, k: cases {
                slot := tprint("slot_%_%", id, k);

                print(out, "if which_% == % {\n", id, k);

                if is_void_case(case_info) {
                    print(out, "if !json_decode_unit_tagged(r, %) { % }\n%.which = cast(type_of(%.which)) %;\n}\n", jai_quote(style.tag), on_fail, target, target, k);

                    continue;
                }

                append(out, case_pointer(g, slot, target, k));
                print(out, "init_%_%: type_of(%.*);\n%.* = init_%_%;\n", id, k, slot, slot, id, k);
                print(out, "if !json_decode_tagged(r, %, %) { % }\n%.which = cast(type_of(%.which)) %;\n}\n", slot, jai_quote(style.tag), on_fail, target, target, k);
            }
        case .ADJACENT;
            emit_find_tag(g, id, style.tag, tags, on_fail);

            print(out, "if !json_begin_object(r) { % }\nfirst_% := true;\nread_% := false;\ntagged_% := false;\n", on_fail, id, id, id);
            print(out, "while true {\nkey_%, status_% := json_object_next(r, *first_%);\nif status_% == .ERROR { % }\nif status_% == .END break;\n", id, id, id, id, fail, id);
            print(out, "if % { if !json_pass_tag(r, *tagged_%, key_%) { % } }\n", key_match(style.tag, tprint("key_%", id)), id, id, fail);
            print(out, "else if % {\n", key_match(style.content, tprint("key_%", id)));
            print(out, "if read_% { if !r.duplicate_last { json_duplicate_field(r, key_%); % }\n", id, id, fail);
            append(out, release);
            print(out, "}\nread_% = true;\n", id);

            for case_info, k: cases {
                print(out, "if which_% == % {\n", id, k);
                emit_decode_case(g, target, id, k, case_info, inner, tprint("json_path_key(r, %); %", jai_quote(style.content), fail));
                print(out, "}\n");
            }

            print(out, "} else if r.deny_unknown { json_unknown_field(r, key_%); % }\n", id, fail);
            print(out, "else if !json_skip_value(r) { % }\n}\n", fail);
            // A `void` case has no content.
            print(out, "if !read_% {\n", id);

            for case_info, k: cases {
                if !is_void_case(case_info) continue;

                print(out, "if which_% == % { %.which = cast(type_of(%.which)) %; } else ", id, k, target, target, k);
            }

            print(out, "{ json_missing_field(r, %); % }\n}\n", jai_quote(style.content), fail);
    }

    print(out, "}\n}\n");
}

// Tries each case in order on the same text: a case that fails leaves nothing behind (its decoder
// freed what it allocated), the reader goes back, and the next case gets its turn. Each attempt is
// a procedure of its own so that its failures can simply return.
//
// Decoding a case reads everything under the value, so a struct that the object's keys and kinds of
// value already rule out (`generate_case_filter`) waits: it is decoded only when no other case
// matched, for its reason in the message. Where two cases only differ further down, both are
// decoded, and what was learned about the values below is kept (see `Json_Attempted`).
emit_decode_untagged :: (g: *Gen, target: string, id: int, cases: [] *Type_Info, style: Enum_Style, on_fail: string) {
    out := *g.out;
    names: String_Builder;
    values := 0; // cases other than `void`
    first := -1;

    for cases {
        if it_index append(*names, ", ");

        append(*names, case_name(it));

        if is_void_case(it) continue;

        values += 1;

        if first < 0 first = it_index;
    }

    name := tprint("Variant(%)", builder_to_string(*names,, temp));

    // The first case's attempt procedure tells this set of attempts apart.
    key := tprint("cast(*void) attempt_%_%", id, first);

    for case_info, k: cases {
        // `null` was taken as the `void` case before any attempt.
        if is_void_case(case_info) continue;

        print(out, "CT_%_% :: type_of(%).case_type_%;\n", id, k, target, k);
        print(out, "attempt_%_% :: (r: *Json_Reader, out: *CT_%_%) -> bool {\n", id, k, id, k);

        // The attempt is a procedure of its own; its ids may not collide with the enclosing ones.
        inside: Gen;
        inside.uid = id * ATTEMPT_IDS + k * ATTEMPT_IDS_PER_CASE;
        inside.type_name = g.type_name;
        inside.field = g.field;

        emit_decode(*inside, "out.*", case_info, style, "return false;");

        if !inside.ok g.ok = false;

        append(out, builder_to_string(*inside.out,, temp));
        print(out, "return true;\n}\n");
    }

    print(out, "json_peek(r);\nmark_% := json_mark(r);\nknown_% := json_recall_attempts(r, %, mark_%);\n", id, id, key, id);
    print(out, "reasons_%: [%] string;\nruled_out_%: [%] bool;\ndone_% := false;\n", id, cases.count, id, cases.count, id);
    // The cases the value may match, then the ones it cannot.
    print(out, "for pass_%: 0..1 {\n", id);

    for case_info, k: cases {
        if is_void_case(case_info) continue;

        slot := tprint("slot_%_%", id, k);

        print(out, "if !done_% && known_%.failed <= % {\n", id, id, k);

        if values > 1 && can_filter(case_info) print(out, "if pass_% == 0 ruled_out_%[%] = !json_case_fits(r, mark_%, CT_%_%);\n", id, id, k, id, id, k);

        print(out, "if ruled_out_%[%] == (pass_% == 1) {\n", id, k, id);
        print(out, "memset(%.payload.data, 0, %.payload.count);\n", target, target);
        append(out, case_pointer(g, slot, target, k));
        print(out, "init_%_%: CT_%_%;\n%.* = init_%_%;\n", id, k, id, k, slot, id, k);
        print(out, "r.attempting += 1;\nheld := attempt_%_%(r, %);\nr.attempting -= 1;\n", id, k, slot);
        print(out, "if held {\n%.which = cast(type_of(%.which)) %;\ndone_% = true;\njson_remember_attempts(r, %, mark_%, known_%, %, \"\");\n} else if !json_note_attempt(r, *reasons_%[%], %, mark_%) {\n%\n}\n}\n}\n", target, target, k, id, key, id, id, k, id, k, jai_quote(case_name(case_info)), id, on_fail);
    }

    print(out, "}\nif !done_% {\nmessage_% := known_%.message;\nif !message_%.count {\n", id, id, id, id);
    // No case may have read the whole value: text that is not JSON is not a mismatch.
    print(out, "if !json_check_value(r, mark_%) { % }\n", id, on_fail);
    print(out, "message_% = tprint(\"no variant of `%` matched: %\", json_join_reasons(reasons_%));\njson_remember_attempts(r, %, mark_%, known_%, %, message_%);\n}\n", id, name, "%", id, key, id, id, cases.count, id);
    print(out, "json_fail_at(r, .TYPE, message_%, mark_%.pos);\n%\n}\n", id, id, on_fail);
}

// Whether reading `info` starts by looking for members that a look at the object can check: a
// struct the generated decoder reads by its fields.
can_filter :: (info: *Type_Info) -> bool {
    return info.type == .STRUCT && !is_json_value(info) && !is_hash_table(info) && !is_maybe(info) && !is_variant(info);
}

// The body of `json_could_be` for T: false only when decoding a T from the value at the reader is
// certain to fail, from its keys and the first byte of each scalar or array, without reading
// anything under it. An error in the text answers true, so the decoder reports it with its path.
generate_case_filter :: (T: Type) -> string {
    plan := analyze(T);

    // A bad declaration is the decoder's to report.
    if !plan.ok || plan.transparent return "return true;";

    builder: String_Builder;
    count := plan.leaves.count;

    print(*builder, "if json_peek(r) != #char \"{\" return false;\nif !json_begin_object(r) return true;\n");

    if count print(*builder, "seen: [%] bool;\n", count);

    print(*builder, "first := true;\nwhile true {\nkey, status := json_object_next(r, *first);\nif status == .ERROR return true;\nif status == .END break;\n");

    chain := false;

    for leaf: plan.leaves {
        if leaf.skip_deserializing continue;

        print(*builder, "%if % ", ifx chain then "else " else "", key_match(leaf.key));
        for alias: leaf.aliases print(*builder, "|| (%) ", key_match(alias));

        print(*builder, "{\nseen[%] = true;\n", it_index);

        wanted := ifx leaf.with.count then "" else first_byte_test(leaf.info, leaf.style);

        if wanted.count print(*builder, "c := json_peek(r);\nif !(%) return false;\n", wanted);

        print(*builder, "}\n");
        chain = true;
    }

    unknown := ifx plan.deny_unknown then "return false;" else "if r.deny_unknown return false;";

    if chain print(*builder, "else { % }\n", unknown);
    else print(*builder, "%\n", unknown);

    print(*builder, "if !json_skip_value(r) return true;\n}\n");

    for leaf: plan.leaves {
        if leaf.skip_deserializing || leaf.optional continue;

        print(*builder, "if !seen[%] && !r.missing_default return false;\n", it_index);
    }

    print(*builder, "return true;\n");

    return builder_to_string(*builder,, temp);
}

// What the first byte `c` of a value of this type has to be, or "" when more than one kind of
// value can be read into it.
first_byte_test :: (info: *Type_Info, style: Enum_Style) -> string {
    NUMBER :: "c == #char \"-\" || (c >= #char \"0\" && c <= #char \"9\")";
    STRING :: "c == #char \"\\\"\"";

    if info.type == {
        case .INTEGER; return NUMBER;
        case .FLOAT; return NUMBER;
        case .BOOL; return "c == #char \"t\" || c == #char \"f\"";
        case .STRING; return STRING;
        case .ARRAY; return "c == #char \"[\"";
        case .ENUM;
            flags := ((cast(*Type_Info_Enum) info).enum_type_flags & .FLAGS) != 0;

            return ifx style.as_number || flags then NUMBER else STRING;
        case; // Other members deliberately do nothing.
    }

    return "";
}

// ---- run time ----

// A place in the document, to come back to.
Json_Mark :: struct {
    pos: int;
    ip: int;
    depth: int;
    key_start: int;
    path: int;
    cur: *Json_Value; // in a tree: the value, and how many arrays and objects were open
    frames: int;
}

json_mark :: (r: *Json_Reader) -> Json_Mark {
    return .{ pos = r.pos, ip = r.ip, depth = r.depth, key_start = r.key_start, path = r.path.count, cur = r.cur, frames = r.frames.count };
}

json_rewind :: (r: *Json_Reader, mark: Json_Mark) {
    r.pos = mark.pos;
    r.ip = mark.ip;
    r.depth = mark.depth;
    r.key_start = mark.key_start;
    r.path.count = mark.path;
    r.cur = mark.cur;
    r.frames.count = mark.frames;
}

// Whether the next value is a string, without consuming it.
json_next_is_string :: (r: *Json_Reader) -> bool {
    return json_peek(r) == #char "\"";
}

// Reads the object of a `void` case of an internally tagged variant: nothing but the tag, whose
// value was already looked at, and members to skip.
json_decode_unit_tagged :: (r: *Json_Reader, tag_key: string) -> bool {
    if !json_begin_object(r) return false;

    first := true;
    tagged := false;

    while true {
        name, status := json_object_next(r, *first);

        if status == .ERROR return false;
        if status == .END return true;

        if name == tag_key {
            if !json_pass_tag(r, *tagged, name) return false;

            continue;
        }

        if r.deny_unknown {
            json_unknown_field(r, name);

            return false;
        }

        if !json_skip_value(r) return false;
    }

    return true;
}

// Skips the value of a tag the variant has already read, at the member `key`. A second one is a
// repeated key, which only `duplicate_keys = .LAST` allows.
json_pass_tag :: (r: *Json_Reader, seen: *bool, key: string) -> bool {
    if seen.* && !r.duplicate_last {
        json_duplicate_field(r, key);

        return false;
    }

    seen.* = true;

    return json_skip_value(r);
}

// Looks in the object at the reader for the member `key`, which must be a string, and returns it
// (valid until the next read): the first one, or with `duplicate_keys = .LAST` the last. The reader is left wherever the search ended: rewind it. `found` is
// false when the object has no such member, and `ok` false after an error was recorded.
json_find_tag :: (r: *Json_Reader, key: string) -> tag: string, found: bool, ok: bool {
    if !json_begin_object(r) return "", false, false;

    first := true;
    last := "";
    present := false;

    while true {
        name, status := json_object_next(r, *first);

        if status == .ERROR return "", false, false;
        if status == .END return last, present, true;

        if name == key {
            tag, ok := json_read_name(r);

            if !ok || !r.duplicate_last return tag, ok, ok;

            last = copy_string(tag,, temp);
            present = true;
        } else if !json_skip_value(r) {
            return "", false, false;
        }
    }

    return "", false, false;
}

// A value one set of untagged attempts was made on. The depth is for a tree that holds the same
// arrays in two places.
Json_Attempt_Place :: struct {
    cases: *void; // one of the attempt procedures
    pos: int;
    cur: *Json_Value;
    depth: int;
}

// What is known about an untagged variant there: the cases before `failed` do not match, and when
// none does, `message` says why. A document reads the same every time, so neither is tried again:
// without this each level of nested untagged variants would multiply the work of the level below.
Json_Attempted :: struct {
    keep: bool; // whether this place can be read again, and has a subtree worth not repeating
    failed: int;
    message: string;
}

attempt_hash :: (place: Json_Attempt_Place) -> u32 {
    mixed := (cast(u64) place.pos) ^ (cast(u64) place.cur) ^ ((cast(u64) place.cases) << 20) ^ ((cast(u64) place.depth) << 48);

    return cast,no_check(u32) ((mixed * 0x9e37_79b9_7f4a_7c15) >> 32);
}

attempt_same :: (a: Json_Attempt_Place, b: Json_Attempt_Place) -> bool {
    return a.cases == b.cases && a.pos == b.pos && a.cur == b.cur && a.depth == b.depth;
}

// Only inside another attempt can the reader come back, and only an object or an array has
// anything under it, so elsewhere nothing is stored.
json_recall_attempts :: (r: *Json_Reader, cases: *void, mark: Json_Mark) -> Json_Attempted {
    if !r.attempting return .{};

    c := json_peek(r);

    if c != #char "{" && c != #char "[" return .{};

    found := table_find_pointer(*r.attempted, Json_Attempt_Place.{ cases, mark.pos, mark.cur, mark.depth });

    if found return found.*;

    return .{ keep = true };
}

json_remember_attempts :: (r: *Json_Reader, cases: *void, mark: Json_Mark, known: Json_Attempted, failed: int, message: string) {
    if !known.keep return;

    table_set(*r.attempted, Json_Attempt_Place.{ cases, mark.pos, mark.cur, mark.depth }, .{ true, failed, message });
}

// The most of one case's reason that goes into the message of a variant no case matched. A reason
// can hold the reasons of nested variants, one per case, so all of each would double with depth.
ATTEMPT_REASON_BYTES :: 256;

// Reads past the value at the reader and comes back; false with the error recorded when the text
// is not JSON or goes past a limit.
json_check_value :: (r: *Json_Reader, mark: Json_Mark) -> bool {
    if !json_skip_value(r) return false;

    json_rewind(r, mark);

    return true;
}

// Whether the value at the reader may decode as a T (see `generate_case_filter`). The reader is
// left where it was.
json_case_fits :: (r: *Json_Reader, mark: Json_Mark, $T: Type) -> bool {
    fits := json_could_be(r, T);

    if r.error.kind != .NONE {
        r.error = .{};
        fits = true;
    }

    json_rewind(r, mark);

    return fits;
}

json_could_be :: (r: *Json_Reader, $T: Type) -> bool {
    #insert -> string {
        return generate_case_filter(T);
    };
}

// The reasons of the cases, in the order the variant declares them.
json_join_reasons :: (reasons: [] string) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for reasons {
        if !it.count continue;

        if builder_string_length(*builder) > 0 append(*builder, "; ");

        append(*builder, it);
    }

    return builder_to_string(*builder,, temp);
}

// An attempt at one case of an untagged variant failed: note why in `why`, forget the error and
// go back to where the attempt began. False, keeping the error and its place, when the fault is
// the document's (not JSON, or past a limit): every case would have to read the same text.
json_note_attempt :: (r: *Json_Reader, why: *string, name: string, mark: Json_Mark) -> bool {
    if r.error.kind == .SYNTAX || r.error.kind == .LIMIT return false;

    message := r.error.message;
    path := render_path(r);

    builder: String_Builder;
    builder.allocator = temp;

    if message.count > ATTEMPT_REASON_BYTES {
        cut := ATTEMPT_REASON_BYTES;

        // Not inside a character.
        while cut && (message[cut] & 0xc0) == 0x80 cut -= 1;

        print(*builder, "`%`: %...", name, slice(message, 0, cut));
    } else {
        print(*builder, "`%`: %", name, message);
    }

    if path.count print(*builder, " (at %)", path);

    why.* = builder_to_string(*builder,, temp);

    r.error = .{};
    json_rewind(r, mark);

    return true;
}

// Whether two variants of the same type hold the same bytes.
json_variant_unchanged :: (a: *$V, b: *V) -> bool {
    if a.which != b.which return false;

    return memcmp(a.payload.data, b.payload.data, a.payload.count) == 0;
}
