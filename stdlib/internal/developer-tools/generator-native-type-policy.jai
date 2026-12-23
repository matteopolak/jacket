#scope_module
#import "Basic";

gm_native_extended_float :: (native: CXType, seen: *[..] CXType, depth := 0) -> bool {
    if depth >= 64 return false;

    native := clang_getCanonicalType(native);
    for previous: seen.* if clang_equalTypes(previous, native) != 0 return false;

    array_add(seen, native);
    if native.kind == .LongDouble return clang_Type_getSizeOf(native) > 8;
    if native.kind == .Pointer || native.kind == .LValueReference || native.kind == .RValueReference || native.kind == .BlockPointer return gm_native_extended_float(clang_getPointeeType(native), seen, depth + 1);
    if native.kind == .ConstantArray || native.kind == .IncompleteArray return gm_native_extended_float(clang_getArrayElementType(native), seen, depth + 1);

    if native.kind == .FunctionProto || native.kind == .FunctionNoProto {
        if gm_native_extended_float(clang_getResultType(native), seen, depth + 1) return true;
        for index: 0..clang_getNumArgTypes(native) - 1 if gm_native_extended_float(clang_getArgType(native, cast(u32) index), seen, depth + 1) return true;
    }

    if native.kind == .Record {
        children := native_children(clang_getTypeDeclaration(native));

        defer array_free(children);

        for child: children {
            if child.kind != .FieldDecl && child.kind != .CXXBaseSpecifier && child.kind != .CXXMethod && child.kind != .StructDecl && child.kind != .UnionDecl continue;
            if gm_native_extended_float(clang_getCursorType(child), seen, depth + 1) return true;
        }
    }

    return false;
}

gm_ignored_extended_declaration :: (cur: CXCursor) -> bool {
    kind := gm_cursor_kind(cur);
    if kind != .STRUCT && kind != .TYPEDEF return false;

    seen: [..] CXType;

    defer array_free(seen);

    return gm_native_extended_float(clang_getCursorType(cur), *seen);
}

// Bytes that hold a `long double` of 10, 12 or 16 bytes, which has no Jai type: `[size] u8`, with the
// member that has it aligned as C aligns it.
gm_extended_float_storage :: (native: CXType) -> *CType {
    session := gm_current_session();
    if !session return null;

    if !session.extended_float_byte {
        byte := Generator_Session.new_owned(session, CType);
        byte.size = 1;
        byte.alignment = 1;
        byte.number_flags = ._8BIT;
        byte.flags = .SHARED;
        session.extended_float_byte = byte;
    }

    result := Generator_Session.new_owned(session, CType);
    result.array_element_type = cast(*CType) session.extended_float_byte;
    result.array_element_count = clang_Type_getSizeOf(native);
    result.size = result.array_element_count;
    result.alignment = clang_Type_getAlignOf(native);

    return result;
}

// Whether `type` is such storage, or an array of it.
gm_is_extended_float_storage :: (type: *CType) -> bool {
    session := gm_current_session();
    if !session || !session.extended_float_byte return false;

    while type {
        if type.type_of_typedef {
            type = type.type_of_typedef.type;
        } else {
            if type.array_element_type == cast(*CType) session.extended_float_byte return true;
            type = type.array_element_type;
        }
    }

    return false;
}

// Whether a value of `native` carries a wide `long double`. C passes it in registers or stack slots of
// its own, which the bytes standing in for it would not be.
gm_passes_extended_float :: (native: CXType, depth := 0) -> bool {
    if depth >= 64 return false;

    native := clang_getCanonicalType(native);
    if native.kind == .LongDouble return clang_Type_getSizeOf(native) > 8;
    if native.kind == .ConstantArray return gm_passes_extended_float(clang_getArrayElementType(native), depth + 1);
    if native.kind != .Record return false;

    children := native_children(clang_getTypeDeclaration(native));

    defer array_free(children);

    for child: children {
        if child.kind != .FieldDecl && child.kind != .CXXBaseSpecifier continue;
        if gm_passes_extended_float(clang_getCursorType(child), depth + 1) return true;
    }

    return false;
}

// Reports a signature the bindings cannot have: one of a type that is not a function's, or one that
// passes a wide `long double` by value.
gm_refuses_signature :: (cur: CXCursor, native: CXType, result: CXType, objc: bool) -> bool {
    if native.kind != .FunctionProto && native.kind != .FunctionNoProto && !objc {
        gm_construction_error("function type construction needs a native function type");
        return true;
    }

    by_value := gm_passes_extended_float(result);

    for 0..clang_getNumArgTypes(native) - 1 by_value ||= gm_passes_extended_float(clang_getArgType(native, cast(u32) it));

    if !by_value return false;

    name := gm_cursor_name(cur);

    gm_construction_error(tprint("unsupported: `%` passes a `long double` wider than 8 bytes by value", name));

    return true;
}
