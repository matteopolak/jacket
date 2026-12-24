#scope_module
#import "Basic";
#import "String";

gm_metadata_native_abi :: () -> bool {
    generator := gm_active_generator();
    if !generator.translation_unit || gm_pointer_size() != 8 return false;

    target := clang_getTranslationUnitTargetInfo(generator.translation_unit);
    if !target return false;

    defer clang_TargetInfo_dispose(target);
    triple := gm_native_text(clang_TargetInfo_getTriple(target));

    supported_cpu := begins_with(triple, "arm64-") || begins_with(triple, "aarch64-") || begins_with(triple, "x86_64-");

    if !supported_cpu return false;

    return contains(triple, "-apple-") || contains(triple, "-linux-") || contains(triple, "-windows-msvc") || contains(triple, "-windows-gnu");
}

// Whether the translation unit's C++ ABI is Itanium's, which gives a virtual destructor two table slots;
// MSVC's gives it one. MinGW-w64 on Windows follows Itanium.
gm_itanium_abi :: () -> bool {
    generator := gm_active_generator();
    if !generator.translation_unit return TARGET_OS != .WINDOWS;

    target := clang_getTranslationUnitTargetInfo(generator.translation_unit);
    if !target return TARGET_OS != .WINDOWS;

    defer clang_TargetInfo_dispose(target);

    return !contains(gm_native_text(clang_TargetInfo_getTriple(target)), "-windows-msvc");
}

gm_vtable_value_type :: (type: *CType, depth := 0) -> bool {
    if depth >= 64 return false;

    type = gm_underlying(type);
    if !type return false;
    if type.pointer_to return true;
    if type.type_of_enum return gm_vtable_value_type(type.type_of_enum.type, depth + 1);
    if type.type_of_function || type.type_of_declaration || type.hardcoded_jai_string return false;
    if type.flags & .VECTOR return false;
    if type.array_element_type return type.array_element_count > 0 && gm_vtable_value_type(type.array_element_type, depth + 1);

    if type.type_of_struct {
        record := type.type_of_struct;

        if type.size <= 0 || type.alignment <= 0 || type.alignment > 8 return false;

        cursor := gm_declaration_cursor(cast(*Declaration) record);
        if clang_Cursor_isNull(cursor) != 0 || !gm_build_declaration(cursor, clang_getCursorSemanticParent(cursor), false) return false;
        if record.flags & (.HAS_CONSTRUCTOR | .HAS_COPY_CONSTRUCTOR | .HAS_MOVE_CONSTRUCTOR | .HAS_DESTRUCTOR | .IS_UNION) return false;
        if record.decl_flags & .TEMPLATE return false;
        if record.parents.count || record.virtual_functions.count || record.template_type_params.count || record.type.template_instantiation_params.count return false;

        fields, position: int;

        for field: record.declarations {
            if !field || field.storage_class == .Static continue;
            if field.kind == .BITFIELD return false;
            if field.kind != .DECLARATION continue;
            if !gm_vtable_value_type(field.type, depth + 1) return false;

            if field.decl_flags & .OMIT_FROM_OUTPUT || field.type.size <= 0 return false;

            alignment, _ := gm_alignment(field.type, field);
            if alignment <= 0 || alignment > type.alignment || (alignment & (alignment - 1)) != 0 return false;

            position = (position + alignment - 1) & ~(alignment - 1);
            if field.bit_offset_in_parent != position * 8 return false;

            position += field.type.size;
            fields += 1;
        }

        return fields > 0 && ((position + type.alignment - 1) & ~(type.alignment - 1)) == type.size;
    }

    if (type.flags & .VOID) != 0 return true;

    return type.size > 0 && type.size <= 8 && (type.number_flags != 0 || (type.flags & .BOOL) != 0);
}

gm_vtable_signature :: (signature: *Function_Type) -> bool {
    if !signature || (signature.flags & .VARIADIC) != 0 || !gm_vtable_value_type(signature.return_type) return false;
    if signature.arguments.count < 0 || (signature.arguments.count > 0 && !signature.arguments.data) return false;
    for argument: signature.arguments if !argument || !gm_vtable_value_type(argument.type) return false;
    return true;
}

gm_vtable_slot_type :: (function: *Function) -> *CType {
    session := gm_current_session();
    generator := gm_active_generator();
    native := function.type.type_of_function;
    type := Generator_Session.new_owned(session, CType);
    type.size = gm_pointer_size();
    type.alignment = type.size;

    if !generator.type_def_void {
        generator.type_def_void = Generator_Session.new_owned(session, CType);
        generator.type_def_void.flags = .VOID | .SHARED;
        generator.type_def_void.size = 0;
        generator.type_def_void.alignment = 1;
    }

    if function.decl_flags & .OMIT_FROM_OUTPUT || native.flags & .DESTRUCTOR {
        type.pointer_to = generator.type_def_void;
        return type;
    }

    // The slot is left an address: a value no procedure type here can pass as C++ does.
    if !gm_vtable_signature(native) {
        log("Bindings_Generator: warning: the virtual method `%` has an untyped table slot: its signature cannot be a Jai procedure type\n", function.name);
        type.pointer_to = generator.type_def_void;
        return type;
    }

    signature := Generator_Session.new_owned(session, Function_Type);

    type.type_of_function = signature;
    // `#cpp_method` places an MSVC aggregate result's hidden pointer after `this` itself.
    signature.return_type = native.return_type;
    signature.flags = (native.flags & ~Function_Type.Flags.INLINE) | .CPP_METHOD;

    for argument: native.arguments Generator_Session.append_owned(session, *signature.arguments, argument);

    return type;
}
