#scope_module
#import "Basic";
#import "String";
#load "generator-vtable-abi.jai";
#load "generator-vector-values.jai";
#load "generator-bitfield-layout.jai";

gm_generated_member :: (session: *Generator_Session.Session, record: *Struct, name: string, type: *CType, offset: int) -> *Declaration {
    member := Generator_Session.new_owned(session, Declaration);
    member.kind = .DECLARATION;
    member.parent = cast(*Declaration) record;
    member.name = Generator_Session.copy_text(session, name);
    member.output_name = Generator_Session.copy_text(session, name);
    member.type = type;
    member.bit_offset_in_parent = offset;
    member.field_alignment = type.alignment;

    return member;
}

// A slot is named for its method, with a numeric suffix when an earlier slot has the name.
// Destructor slots and names that are not identifiers keep a positional name.
gm_vtable_slot_name :: (function: *Function, index: int, table: *Struct) -> string {
    positional := tprint("slot_%", index);
    if function.type && function.type.type_of_function && function.type.type_of_function.flags & .DESTRUCTOR return positional;

    base := ifx function.output_name.count then function.output_name else function.name;
    if begins_with(base, "operator") base = replace_operator_name(base);

    base = avoid_reserved_names(base);
    if !looks_like_valid_identifier(base) return positional;

    name := base;

    for suffix: 1..gm_vtable_member_count(table) + 1 {
        if !gm_vtable_name_taken(table, name) break;

        name = tprint("%_%", base, suffix);
    }

    return name;
}

// The members of a vtable record, counting those it reaches through the parent table it embeds.
gm_vtable_member_count :: (table: *Struct) -> int {
    count := 0;

    for member: table.declarations {
        count += 1;

        embedded := ifx member && member.type then member.type.type_of_struct else null;
        if member && (member.decl_flags & .QUALIFIER_USING) != 0 && embedded count += gm_vtable_member_count(embedded);
    }

    return count;
}

gm_vtable_name_taken :: (table: *Struct, name: string) -> bool {
    for member: table.declarations {
        if !member continue;
        if member.output_name == name return true;

        embedded := ifx member.type then member.type.type_of_struct else null;
        if (member.decl_flags & .QUALIFIER_USING) != 0 && embedded && gm_vtable_name_taken(embedded, name) return true;
    }

    return false;
}

// A derived record can hold its base as one field only when its own fields start after the base's whole size.
// Where they reuse the base's tail padding the base's fields are repeated in the record instead.
gm_can_embed_parent :: (record: *Struct, parent: *Struct) -> bool {
    for declaration: record.declarations {
        if !declaration || declaration.kind != .DECLARATION || declaration.storage_class == .Static || (declaration.decl_flags & .IS_METADATA) != 0 continue;
        if declaration.bit_offset_in_parent >= 0 && declaration.bit_offset_in_parent / 8 < parent.type.size return false;
    }

    return true;
}

gm_overlay_place :: (record: *Struct, declaration: *Declaration) -> *Declaration {
    for overlay: record.overlays if overlay.declaration == declaration return overlay.place;

    return null;
}

gm_metadata_byte_storage :: (bytes: s64) -> *CType {
    session := gm_current_session();
    generator := gm_active_generator();

    if !generator.type_def_u8 {
        generator.type_def_u8 = Generator_Session.new_owned(session, CType);
        generator.type_def_u8.size = 1;
        generator.type_def_u8.alignment = 1;
        generator.type_def_u8.number_flags = ._8BIT;
        generator.type_def_u8.flags = .SHARED;
    }

    type := Generator_Session.new_owned(session, CType);
    type.array_element_type = generator.type_def_u8;
    type.array_element_count = bytes;
    type.size = bytes;
    type.alignment = 1;

    return type;
}

gm_empty_record_storage :: (record: *Struct, info: *Struct_Extra_Info) {
    if record.type.size <= 0 || info.vtable_struct return;
    for field: info.modified_declarations if field && (field.kind == .DECLARATION || field.kind == .BITFIELD) && field.storage_class != .Static && field.type && field.type.size > 0 return;
    // An anonymous union or struct member lays out its own members in this record.
    for member: info.modified_declarations if member && member.kind == .STRUCT && ((cast(*Struct) member).flags & .IS_ANON) != 0 && member.type && member.type.size > 0 return;

    session := gm_current_session();
    name: string;

    for suffix: 0..record.declarations.count * 3 {
        candidate := tprint("__storage_%", suffix);
        taken := false;

        for member: record.declarations if member && (member.name == candidate || member.output_name == candidate || member.outputted_jai_name == candidate) taken = true;

        if !taken {
            name = Generator_Session.copy_text(session, candidate);
            break;
        }
    }

    info.padding_declaration = gm_generated_member(session, record, name, gm_metadata_byte_storage(record.type.size), 0);
    Generator_Session.append_movable_owned(session, *info.modified_declarations, info.padding_declaration);
}

gm_metadata_cache :: (record: *Struct, info: *Struct_Extra_Info) -> *Struct_Extra_Info {
    generator := gm_active_generator();
    result := GM_Table.table_add(*generator.extra_infos, record, info.*);

    info.* = .{};

    // Hash-table growth relocates values. Repair every retained parent-info link.
    for *entry: generator.extra_infos.entries {
        if entry.hash < GM_Table.FIRST_VALID_HASH continue;
        if entry.value.vtable_parent entry.value.vtable_parent_info = GM_Table.table_find_pointer(*generator.extra_infos, entry.value.vtable_parent);
    }

    return result;
}

gm_declaration_cursor :: (declaration: *Declaration) -> CXCursor {
    generator := gm_active_generator();
    for entry: generator.declarations_by_cursor.entries {
        if entry.hash >= GM_Table.FIRST_VALID_HASH && entry.value == declaration return entry.key;
    }

    return clang_getNullCursor();
}

gm_native_override :: (function: *Function, inherited: *Function) -> bool {
    cursor := gm_declaration_cursor(cast(*Declaration) function);
    base := gm_declaration_cursor(cast(*Declaration) inherited);

    if clang_Cursor_isNull(cursor) != 0 || clang_Cursor_isNull(base) != 0 {
        gm_construction_error("virtual override metadata requires canonical native function cursors");
        return false;
    }

    overridden: *CXCursor;
    count: u32;

    clang_getOverriddenCursors(cursor, *overridden, *count);
    defer if overridden clang_disposeOverriddenCursors(overridden);
    for i: 0..cast(s64) count - 1 if clang_equalCursors(clang_getCanonicalCursor(overridden[i]), clang_getCanonicalCursor(base)) != 0 return true;

    return false;
}

gm_polymorphic_field_layout :: (record: *Struct, info: *Struct_Extra_Info) -> bool {
    session := gm_current_session();
    output: [..] *Declaration;
    position: s64;

    for field: info.modified_declarations {
        if !field || field.kind != .DECLARATION || field.storage_class == .Static || (field.decl_flags & .IS_METADATA) != 0 || gm_overlay_place(record, field) {
            Generator_Session.append_movable_owned(session, *output, field);
            continue;
        }

        alignment, _ := gm_alignment(field.type, field);
        if !field.type || field.type.size < 0 || field.bitfield_width >= 0 || field.bit_offset_in_parent < 0 || field.bit_offset_in_parent % 8 != 0 ||
           alignment <= 0 || (alignment & (alignment - 1)) != 0 || position > 0x7fffffffffffffff - (alignment - 1) {
            gm_construction_error("polymorphic field layout needs supported byte-aligned complete fields");
            return false;
        }

        offset := field.bit_offset_in_parent / 8;
        natural_offset := (position + alignment - 1) & ~(alignment - 1);

        if offset < natural_offset || offset > record.type.size || field.type.size > record.type.size - offset {
            gm_construction_error("polymorphic field layout overlaps or exceeds native record bounds");
            return false;
        }

        if offset > natural_offset {
            type := gm_metadata_byte_storage(offset - position);
            name: string;

            for suffix: 0..info.modified_declarations.count * 3 {
                candidate := tprint("__padding_%_%", position, suffix);
                taken := false;

                for member: info.modified_declarations if member && (member.name == candidate || member.output_name == candidate || member.outputted_jai_name == candidate) taken = true;

                if !taken {
                    name = Generator_Session.copy_text(session, candidate);
                    break;
                }
            }

            padding := gm_generated_member(session, record, name, type, position * 8);
            if !info.padding_declaration info.padding_declaration = padding;

            Generator_Session.append_movable_owned(session, *output, padding);
        }

        Generator_Session.append_movable_owned(session, *output, field);
        position = offset + field.type.size;
    }

    array_free(info.modified_declarations);
    info.modified_declarations = output;
    output = type_of(output).{};

    return true;
}

gm_metadata_virtual_members :: (record: *Struct) -> bool {
    cursor := gm_declaration_cursor(cast(*Declaration) record);
    if clang_Cursor_isNull(cursor) != 0 {
        if record.virtual_functions.count == 0 return true;
        gm_construction_error("virtual metadata requires the canonical native record cursor");
        return false;
    }

    generator := gm_active_generator();
    definition := clang_getCursorDefinition(cursor);

    if clang_Cursor_isNull(definition) == 0 cursor = definition;

    children := native_children(cursor);

    defer array_free(children);

    for child: children {
        if child.kind != .CXXMethod && child.kind != .ConversionFunction && child.kind != .Destructor continue;
        if clang_CXXMethod_isVirtual(child) == 0 continue;

        found, declaration := GM_Table.table_find(*generator.declarations_by_cursor, clang_getCanonicalCursor(child));
        if found && declaration && declaration.kind == .FUNCTION {
            function := cast(*Function) declaration;
            if (function.flags & .VIRTUAL) != 0 && array_find(record.virtual_functions, function) continue;
        }

        gm_construction_error("record metadata contains an unrepresented native virtual member");

        return false;
    }

    return true;
}

// The members to write for `record`. A C++ record whose layout the generator cannot describe, such as one with two bases
// that hold data, is written as its bytes with its functions, so that it and what uses it stay.
gm_record_metadata :: (record: *Struct, depth := 0) -> *Struct_Extra_Info {
    session := gm_current_session();
    if !session return null;

    errors_before := session.model_errors;
    failed_before := session.failed;
    info := gm_record_layout(record, depth);

    if info || failed_before || !record || !record.type || record.type.type_of_struct != record return info;
    // A template has no size of its own.
    if record.type.size <= 0 || record.type.alignment <= 0 || record.template_type_params.count return null;
    // Where no error may be counted, one is recorded as a failure.
    if session.failed && errors_before != 0xffffffffffffffff return null;

    session.model_errors = errors_before;
    session.failed = false;

    return gm_opaque_record(record);
}

gm_opaque_record :: (record: *Struct) -> *Struct_Extra_Info {
    session := gm_current_session();
    bytes := gm_metadata_byte_storage(record.type.size);
    bytes.alignment = record.type.alignment;

    info: Struct_Extra_Info;
    info.struct_alignment = record.type.alignment;
    info.largest_natural_alignment = record.type.alignment;
    info.has_field = true;
    info.has_nonzero_sized_field = true;
    info.padding_declaration = gm_generated_member(session, record, gm_unused_member_name(session, record, "bytes"), bytes, 0);
    info.padding_declaration.explicit_field_alignment = record.type.alignment;
    info.padding_declaration.comment.text = Generator_Session.copy_text(session, "// This record's C++ layout has no Jai form, so these are its bytes.");
    record.overlays.count = 0;

    log("Bindings_Generator: warning: `%` is written as its bytes: its C++ layout has no Jai form\n", record.name);
    Generator_Session.append_movable_owned(session, *info.modified_declarations, info.padding_declaration);

    for member: record.declarations {
        if !member continue;

        data := member.kind == .BITFIELD || (member.kind == .DECLARATION && member.storage_class != .Static) ||
                (member.kind == .STRUCT && ((cast(*Struct) member).flags & .IS_ANON) != 0);
        if data continue;

        Generator_Session.append_movable_owned(session, *info.modified_declarations, member);
        Generator_Session.append_movable_owned(session, *info.all_scope_declarations, member);
    }

    return gm_metadata_cache(record, *info);
}

gm_record_layout :: (record: *Struct, depth: int) -> *Struct_Extra_Info { // jailint: allow(cognitive_complexity)
    generator := gm_active_generator();
    session := gm_current_session();

    if !generator || !session return null;

    if !record || !record.type || record.type.type_of_struct != record {
        gm_construction_error("record metadata lacks its canonical type backlink");
        return null;
    }

    cached := GM_Table.table_find_pointer(*generator.extra_infos, record);
    if cached return cached;

    if depth >= 64 {
        gm_construction_error("cyclic or excessively deep inheritance metadata");
        return null;
    }

    if record.parents.count < 0 || record.virtual_functions.count < 0 || record.declarations.count < 0 ||
       (record.parents.count > 0 && !record.parents.data) || (record.virtual_functions.count > 0 && !record.virtual_functions.data) || (record.declarations.count > 0 && !record.declarations.data) {
        gm_construction_error("malformed record metadata member storage");
        return null;
    }

    if record.declarations.count > 0x7fffffffffffffff / size_of(*Declaration) || record.virtual_functions.count > 0x7fffffffffffffff / size_of(*Function) || record.parents.count > 0x7fffffffffffffff / size_of(*Declaration) {
        gm_construction_error("record metadata member storage size overflows");
        return null;
    }

    if record.virtual_functions.count > 0 || record.parents.count > 0 {
        for member: record.declarations if member && member.kind == .BITFIELD {
            gm_construction_error("grouped bitfield inheritance/polymorphic layout requires unsupported ABI metadata");
            return null;
        }
    }

    if record.parents.count > 1 {
        gm_construction_error("multiple-inheritance adjustment metadata is unsupported");
        return null;
    }

    if !gm_metadata_virtual_members(record) return null;

    info: Struct_Extra_Info;
    info.struct_alignment = record.type.alignment;
    parent_info: *Struct_Extra_Info;
    parent_record: *Struct;
    plain_parent := false;

    if record.parents.count {
        parent_declaration := record.parents[0];
        parent_type := ifx parent_declaration then gm_underlying(parent_declaration.type) else null;

        if !parent_type || !parent_type.type_of_struct || parent_type.template_instantiation_params.count {
            gm_construction_error("inheritance metadata requires an ordinary represented parent");
            return null;
        }

        parent := parent_type.type_of_struct;

        parent_record = parent;
        phase := gm_scope_index(session, cast(*Declaration) parent);

        if phase >= 0 && session.scope_states[phase].stage != .FULL {
            native := gm_declaration_cursor(cast(*Declaration) parent);
            if clang_Cursor_isNull(native) != 0 || !gm_build_declaration(native, clang_getCursorSemanticParent(native), false) {
                if !session.failed gm_construction_error("inheritance metadata cannot populate the canonical parent");
                return null;
            }
        }

        parent_info = gm_record_metadata(parent, depth + 1);
        if !parent_info return null;

        if !parent_info.vtable_struct {
            // A record that adds a virtual function puts its table pointer before a nonpolymorphic base.
            if record.virtual_functions.count > 0 {
                gm_construction_error("a polymorphic record with a nonpolymorphic base is unsupported");
                return null;
            }

            plain_parent = true;
        } else {
            info.vtable_parent = parent;
            info.vtable_parent_info = parent_info;
            info.vtable_parent_declaration = parent_declaration;
            for function: parent_info.vtable Generator_Session.append_movable_owned(session, *info.vtable, function);
        }
    }

    inherited_slots := info.vtable.count;

    // MSVC groups newly declared same-name methods in reverse declaration order.
    // Overrides below still replace their inherited slots by native identity.
    ordered: [..] *Function;

    defer array_free(ordered);

    for function: record.virtual_functions {
        if TARGET_OS != .WINDOWS {
            array_add(*ordered, function);
            continue;
        }

        if array_find(ordered, function) continue;

        for reverse_index: 0..record.virtual_functions.count - 1 {
            candidate := record.virtual_functions[record.virtual_functions.count - 1 - reverse_index];
            if candidate && function && candidate.name == function.name array_add(*ordered, candidate);
        }
    }

    for function: ordered {
        if !function || !function.type || !function.type.type_of_function {
            gm_construction_error("virtual metadata lacks a function signature");
            return null;
        }

        signature := function.type.type_of_function;
        destructor := (signature.flags & .DESTRUCTOR) != 0;

        replaced := false;

        for index: 0..inherited_slots - 1 {
            inherited := info.vtable[index];
            if inherited.name != function.name continue;

            errors_before := session.model_errors;

            if !gm_native_override(function, inherited) {
                if session.failed || session.model_errors != errors_before return null;
                continue;
            }

            if !destructor && !functions_are_equivalent(inherited, function, true) {
                gm_construction_error("native override signature exceeds public type-comparison support");
                return null;
            }

            if !destructor && !is_same_type(inherited.type.type_of_function.return_type, signature.return_type) {
                gm_construction_error("covariant virtual return adjustment is unsupported");
                return null;
            }

            info.vtable[index] = function;
            replaced = true;
            if !destructor break;
        }

        if !replaced {
            Generator_Session.append_movable_owned(session, *info.vtable, function);
            if destructor && gm_itanium_abi() Generator_Session.append_movable_owned(session, *info.vtable, function);
        }
    }

    if info.vtable.count {
        if !gm_metadata_native_abi() {
            gm_construction_error("vtable metadata requires a supported 64-bit macOS, Linux or MSVC Windows native ABI");
            return null;
        }

        pointer_size := gm_pointer_size();
        table := Generator_Session.new_owned(session, Struct);
        table.kind = .STRUCT;
        table.name = Generator_Session.copy_text(session, tprint("%_VTable", record.name));
        table.output_name = Generator_Session.copy_text(session, tprint("%_VTable", gm_name(cast(*Declaration) record)));
        table.flags = .IS_VTABLE;
        table.decl_flags = .IS_METADATA | .TYPE_INFO_NONE;
        table.type = Generator_Session.new_owned(session, CType);
        table.type.type_of_struct = table;
        table.type.size = info.vtable.count * pointer_size;
        table.type.alignment = pointer_size;
        info.vtable_struct = table;

        // The table holds only the slots the record adds; the parent's come in through its table.
        if parent_info {
            inherited := gm_generated_member(session, table, "vtable", parent_info.vtable_struct.type, 0);
            inherited.decl_flags = .QUALIFIER_USING;
            Generator_Session.append_owned(session, *table.declarations, inherited);
        }

        for index: inherited_slots..info.vtable.count - 1 {
            function := info.vtable[index];
            type := gm_vtable_slot_type(function);

            if !type return null;

            field := gm_generated_member(session, table, gm_vtable_slot_name(function, index, table), type, index * pointer_size * 8);

            if !type.type_of_function {
                reason := "";
                if !(function.decl_flags & .OMIT_FROM_OUTPUT) && !(function.type.type_of_function.flags & .DESTRUCTOR) reason = "; its signature cannot be a Jai procedure type";
                field.comment.text = Generator_Session.copy_text(session, tprint("// C++ virtual: %%", function.name, reason));
            }

            Generator_Session.append_owned(session, *table.declarations, field);
        }

        pointer := Generator_Session.new_owned(session, CType);
        pointer.pointer_to = table.type;
        pointer.size = pointer_size;
        pointer.alignment = pointer_size;
        info.vtable_pointer_declaration = gm_generated_member(session, record, gm_unused_member_name(session, record, "vtable"), pointer, 0);

        if parent_info && gm_can_embed_parent(record, parent_record) {
            // `#as using,except(vtable) base: Base;` plus `#overlay (base) vtable: *Table;`
            parent_type := gm_underlying(record.parents[0].type);
            base := gm_generated_member(session, record, gm_unused_member_name(session, record, to_lower_copy(parent_record.output_name)), parent_type, 0);
            base.decl_flags = .QUALIFIER_AS | .QUALIFIER_USING;
            base.using_except = Generator_Session.copy_text(session, parent_info.vtable_pointer_declaration.output_name);
            info.vtable_pointer_declaration.decl_flags |= .OMIT_FROM_CHECKS;
            info.vtable_pointer_declaration.comment.text = Generator_Session.copy_text(session, tprint("// Overlay parent's vtable with %’s vtable", record.output_name));

            Generator_Session.append_owned(session, *record.overlays, Declaration_Overlay.{ info.vtable_pointer_declaration, base });
            Generator_Session.append_movable_owned(session, *info.modified_declarations, base);
            Generator_Session.append_movable_owned(session, *info.modified_declarations, info.vtable_pointer_declaration);
        } else if parent_info {
            // The parent's fields are repeated in order, with this record's pointer where the parent's was.
            parent_pointer := parent_info.vtable_pointer_declaration;
            place := gm_overlay_place(parent_record, parent_pointer);
            substituted := false;

            for field: parent_info.modified_declarations {
                if !field continue;

                if field == parent_pointer {
                    if place {
                        info.vtable_pointer_declaration.decl_flags |= .OMIT_FROM_CHECKS;
                        Generator_Session.append_owned(session, *record.overlays, Declaration_Overlay.{ info.vtable_pointer_declaration, place });
                    }

                    Generator_Session.append_movable_owned(session, *info.modified_declarations, info.vtable_pointer_declaration);
                    substituted = true;
                    continue;
                }

                if field.kind != .DECLARATION continue;

                Generator_Session.append_movable_owned(session, *info.modified_declarations, field);
            }

            if !substituted {
                gm_construction_error("inherited vtable pointer is missing from the parent's members");
                return null;
            }
        } else {
            Generator_Session.append_movable_owned(session, *info.modified_declarations, info.vtable_pointer_declaration);
        }
    }

    if plain_parent {
        if gm_can_embed_parent(record, parent_record) {
            // `#as using base: Base;` holds the parent's whole layout at the start of the record.
            parent_type := gm_underlying(record.parents[0].type);
            base := gm_generated_member(session, record, gm_unused_member_name(session, record, to_lower_copy(parent_record.output_name)), parent_type, 0);
            base.decl_flags = .QUALIFIER_AS | .QUALIFIER_USING;
            Generator_Session.append_movable_owned(session, *info.modified_declarations, base);
        } else {
            // This record's fields start inside the parent's tail padding, so the parent's fields are repeated in order.
            for field: parent_info.modified_declarations {
                if field && field.kind == .DECLARATION Generator_Session.append_movable_owned(session, *info.modified_declarations, field);
            }
        }
    }

    grouped := false;

    if !info.vtable_struct && !record.parents.count && !record.template_type_params.count grouped = gm_group_bitfields(session, record, *info);

    for declaration: record.declarations {
        if !grouped Generator_Session.append_movable_owned(session, *info.modified_declarations, declaration);
        Generator_Session.append_movable_owned(session, *info.all_scope_declarations, declaration);
    }

    if (info.vtable_struct || plain_parent) && !gm_polymorphic_field_layout(record, *info) return null;

    gm_empty_record_storage(record, *info);

    for field: info.modified_declarations {
        if !field || (field.kind != .DECLARATION && field.kind != .BITFIELD) || field.storage_class == .Static || (field.decl_flags & .IS_METADATA) != 0 continue;

        info.has_field = true;

        if field.type {
            if field.type.size > 0 info.has_nonzero_sized_field = true;
            info.largest_natural_alignment = max(info.largest_natural_alignment, field.type.alignment);
        }

        if field.kind == .BITFIELD {
            alignment_type := (cast(*Bitfield) field).alignment_type;
            if alignment_type info.largest_natural_alignment = max(info.largest_natural_alignment, alignment_type.alignment);
        }
    }

    if (record.flags & .IS_RAW) != 0 info.raw_struct = record;
    if info.vtable_struct Generator_Session.append_owned(session, *record.metadata, cast(*Declaration) info.vtable_struct);

    return gm_metadata_cache(record, *info);
}
