#scope_module

// A constant `<name>_UID` for each record with a `uuid` attribute: the value of `__uuidof(name)`, which a program passes
// to `QueryInterface` and to the functions that create an object.
ii_declare_identifiers :: (generator: *Generator, owner: *Generator_Session.Session, input: *Generator_Session.Parse_Input) {
    found: II_Interfaces;

    defer array_free(found.names);
    defer array_free(found.records);
    ii_find(*found, clang_getTranslationUnitCursor(generator.translation_unit), generator);
    if !found.records.count || clang_Cursor_isNull(found.identifier) != 0 return;

    lines: String_Builder;

    defer free_buffers(*lines);

    // MinGW's headers define `__uuidof` as a macro that reads no attribute.
    append(*lines, "#undef __uuidof\n");
    print_to_builder(*lines, "template <const _GUID &> struct %;\n", II_PREFIX);
    for name, index: found.names print_to_builder(*lines, "typedef %1<__uuidof(%2)> %1_%3;\n", II_PREFIX, name, index);

    text := builder_to_string(*lines);

    defer free(text);
    unit := binding_parse_probe_source(input, generator, text);
    if !unit return;

    defer clang_disposeTranslationUnit(unit);
    values := native_children(clang_getTranslationUnitCursor(unit));

    defer array_free(values);

    for value: values {
        if value.kind != .TypedefDecl continue;

        is_probe, _, digits := split_from_left(gm_native_text(clang_getCursorSpelling(value)), II_PROBE);
        if !is_probe continue;

        index, is_index := string_to_int(digits);
        if !is_index || index < 0 || index >= found.records.count continue;

        // The compiler writes the argument as `GUID{8ba5fb08-5195-40e2-ac58-0d989c3a0102}`.
        spelling := gm_native_text(clang_getTypeSpelling(clang_getCanonicalType(clang_getCursorType(value))));
        opened, _, rest := split_from_left(spelling, "GUID{");
        closed, identifier, _ := split_from_left(rest, "}");

        if opened && closed ii_add_constant(generator, owner, found.records[index], found.identifier, identifier);
    }
}

#scope_file

II_PREFIX :: "__jai_uid";
II_PROBE :: "__jai_uid_";

II_Interfaces :: struct {
    // The records with a `uuid`, and their names in C++.
    records: [..] *Declaration;
    names: [..] string;
    // The typedef `GUID` of the headers, or the record `_GUID` when they have none.
    identifier: CXCursor;
}

ii_find :: (found: *II_Interfaces, scope: CXCursor, generator: *Generator) {
    children := native_children(scope);

    defer array_free(children);

    for child: children {
        if child.kind == .LinkageSpec || child.kind == .UnexposedDecl {
            ii_find(found, child, generator);
            continue;
        }

        if child.kind == .TypedefDecl && gm_native_text(clang_getCursorSpelling(child)) == "GUID" found.identifier = child;
        if child.kind != .StructDecl && child.kind != .ClassDecl continue;

        name := gm_native_text(clang_getCursorSpelling(child));
        if name == "_GUID" && found.identifier.kind != .TypedefDecl found.identifier = child;
        if !ii_has_uuid(child) continue;

        known, declaration := II_Table.table_find(*generator.declarations_by_cursor, clang_getCanonicalCursor(child));
        if !known || declaration.kind != .STRUCT || (declaration.decl_flags & .OMIT_FROM_OUTPUT) != 0 || array_find(found.records, declaration) continue;

        array_add(*found.records, declaration);
        array_add(*found.names, name);
    }
}

// libclang has no kind for the `uuid` attribute, so it is told by its first token.
ii_has_uuid :: (record: CXCursor) -> bool {
    children := native_children(record);

    defer array_free(children);

    for child: children {
        if child.kind != .UnexposedAttr continue;

        unit := clang_Cursor_getTranslationUnit(child);
        tokens: *CXToken;
        count: u32;

        clang_tokenize(unit, clang_getCursorExtent(child), *tokens, *count);

        defer clang_disposeTokens(unit, tokens, count);
        if count && gm_native_text(clang_getTokenSpelling(unit, tokens[0])) == "uuid" return true;
    }

    return false;
}

// Adds the constant of `record` after it. `text` is the identifier in hexadecimal, as five groups with a dash between.
ii_add_constant :: (generator: *Generator, owner: *Generator_Session.Session, record: *Declaration, identifier: CXCursor, text: string) {
    groups := split(text, "-");

    defer array_free(groups);
    if groups.count != 5 || groups[3].count != 4 || groups[4].count != 12 return;

    bytes: [8] *Expression;

    for *bytes {
        group := ifx it_index < 2 then groups[3] else groups[4];
        start := (ifx it_index < 2 then it_index else it_index - 2) * 2;
        it.* = ii_number(owner, slice(group, start, 2));
    }

    tail := Generator_Session.new_owned(owner, Struct_Literal);
    tail.is_array = true;
    tail.values = Generator_Session.copy_array(owner, bytes);

    value := Generator_Session.new_owned(owner, Struct_Literal);
    value.values = Generator_Session.copy_array(owner, *Expression.[ii_number(owner, groups[0]), ii_number(owner, groups[1]), ii_number(owner, groups[2]), tail]);

    constant := Generator_Session.new_owned(owner, Declaration);
    constant.kind = .DECLARATION;
    constant.name = Generator_Session.copy_text(owner, tprint("%_UID", record.output_name));
    constant.output_name = constant.name;
    constant.location = record.location;
    constant.decl_flags = .IS_CONST;
    constant.type = gm_build_type(clang_getCursorType(identifier), identifier, true, 0);
    constant.expression = value;
    if !constant.type return;

    members := *generator.global_scope.members;

    Generator_Session.append_owned(owner, members, constant);

    place := members.count - 1;

    while place > 0 && members.data[place - 1] != record {
        members.data[place] = members.data[place - 1];
        place -= 1;
    }

    members.data[place] = constant;
}

ii_number :: (owner: *Generator_Session.Session, hexadecimal: string) -> *Expression {
    result := Generator_Session.new_owned(owner, Literal);
    result.literal_kind = .INTEGER;
    result.int_value = string_to_int(hexadecimal, 16);

    return result;
}

#import "Basic";
#import "String";
II_Table :: #import "Hash_Table";
