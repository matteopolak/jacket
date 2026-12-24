// SIMD vectors (`__m128`, `float32x4_t` and other vector types) and the functions that pass one by value.
//
// A vector is written as an array with C's alignment, which lays it out as C does but is not passed in the registers C
// passes a vector in. A C++ function that takes or returns one, or a record holding one, is therefore called through a
// wrapper in the unit of `generate_inline_definitions`, which takes pointers. The same wrapper stands in for a virtual
// method whose table slot cannot be typed, and takes a template instance by value: an instance C++ has not needed yet
// has no layout for the compiler to classify. A constructor or destructor the headers define goes through one too.
#scope_module
#import "Basic";

// The vector `native`, whose canonical type is `canonical`, as an array of its elements.
gm_vector_type :: (native: CXType, canonical: CXType, cur: CXCursor, depth: int) -> *CType {
    session := gm_current_session();
    generator := gm_active_generator();
    element := clang_getElementType(canonical);
    count := clang_getNumElements(canonical);
    size := clang_Type_getSizeOf(canonical);

    result := Generator_Session.new_owned(session, CType);
    result.size = size;
    result.alignment = clang_Type_getAlignOf(canonical);
    result.flags |= .VECTOR;

    // An element the module has no type for, such as `__bf16`, leaves the vector as its bytes.
    if gm_scalar_slot(generator, element) && count > 0 && count * clang_Type_getSizeOf(element) == size {
        result.array_element_type = gm_build_type(element, cur, false, depth + 1);
        result.array_element_count = count;
        if !result.array_element_type return null;
    } else {
        bytes := gm_metadata_byte_storage(size);
        result.array_element_type = bytes.array_element_type;
        result.array_element_count = size;
    }

    return gm_apply_qualifiers(result, native);
}

// Whether a value of `type` holds a vector: it is one, or a record or array with one inside. A pointer holds none.
gm_holds_vector :: (type: *CType, depth := 0) -> bool {
    if depth > 64 return false;

    while type && (type.type_of_typedef || type.type_of_enum) {
        if type.type_of_enum return false;
        type = type.type_of_typedef.type;
    }

    if !type || type.pointer_to return false;
    if type.flags & .VECTOR return true;
    if type.array_element_type return gm_holds_vector(type.array_element_type, depth + 1);
    if !type.type_of_struct return false;

    record := type.type_of_struct;

    for parent: record.parents if parent && gm_holds_vector(parent.type, depth + 1) return true;

    for member: record.declarations {
        if !member || member.storage_class == .Static continue;

        anonymous := member.kind == .STRUCT && ((cast(*Struct) member).flags & .IS_ANON) != 0;
        if member.kind != .DECLARATION && !anonymous continue;
        if gm_holds_vector(member.type, depth + 1) return true;
    }

    return false;
}

// Whether a signature passes a vector by value, in its result or a parameter.
gm_signature_holds_vector :: (type: *Function_Type) -> bool {
    if !type return false;
    if gm_holds_vector(type.return_type) return true;
    for argument: type.arguments if argument && gm_holds_vector(argument.type) return true;

    return false;
}

// Whether a value of `type` is an instance of a template, whose way through registers is the compiler's to say.
gm_holds_instance :: (type: *CType) -> bool {
    while type && type.type_of_typedef type = type.type_of_typedef.type;

    return type != null && !type.pointer_to && type.template_instantiation_params.count > 0;
}

gm_signature_holds_instance :: (type: *Function_Type) -> bool {
    if gm_holds_instance(type.return_type) return true;
    for argument: type.arguments if argument && gm_holds_instance(argument.type) return true;

    return false;
}

// Whether `function` is a constructor or destructor the headers define. A compiler need not write a symbol for one,
// never writes one for a function forced inline, and neither has an address to ask for it with.
gm_is_header_lifetime_function :: (function: *Function) -> bool {
    options := gp_current_options();
    if !options || !options.inline_definitions_name return false;
    if !(function.type.type_of_function.flags & .INLINE) || function.flags & .PURE_VIRTUAL return false;

    cursor := gm_declaration_cursor(cast(*Declaration) function);
    if clang_Cursor_isNull(cursor) != 0 || (cursor.kind != .Constructor && cursor.kind != .Destructor) return false;

    return !gm_has_no_definition_to_keep(function);
}

// Whether `function` can only, or best, be called through a wrapper that takes pointers.
gm_needs_value_wrapper :: (function: *Function) -> bool {
    if !function || !function.type || !function.type.type_of_function return false;

    type := function.type.type_of_function;
    if type.flags & (.OBJC_METHOD | .OBJC_CLASS_METHOD) return false;
    if gm_is_header_lifetime_function(function) && !gm_value_wrapper_refusal(function) return true;
    if type.flags & .DESTRUCTOR return false;
    if gm_signature_holds_vector(type) return true;
    // Without a wrapper an instance is passed as the plain record its fields make, which is right for a trivial one.
    if gm_signature_holds_instance(type) && !gm_value_wrapper_refusal(function) return true;

    return (function.flags & .VIRTUAL) != 0 && gm_metadata_native_abi() && !gm_vtable_signature(type);
}

// Whether the result or a parameter of the function type `signature` is a record the headers only declare, of which
// C++ can copy no value.
gm_passes_undefined_record :: (signature: CXType) -> bool {
    undefined :: (value: CXType) -> bool {
        canonical := clang_getCanonicalType(value);

        return canonical.kind == .Record && clang_Type_getSizeOf(canonical) == cast(s64) CXTypeLayoutError.Incomplete;
    }

    if undefined(clang_getResultType(signature)) return true;

    for 0..clang_getNumArgTypes(signature) - 1 if undefined(clang_getArgType(signature, cast(u32) it)) return true;

    return false;
}

// Why no wrapper can be written for `function`, or "" when one can.
gm_value_wrapper_refusal :: (function: *Function) -> string {
    options := gp_current_options();
    if !options || !options.inline_definitions_name return "passes a SIMD vector by value, which only a C++ library built with its inline definitions unit can take";

    cursor := gm_declaration_cursor(cast(*Declaration) function);
    if clang_Cursor_isNull(cursor) != 0 return "passes a SIMD vector by value and has no declaration to wrap";

    type := function.type.type_of_function;

    if gm_passes_undefined_record(clang_getCursorType(cursor)) return "passes by value a record the headers do not define";
    if type.flags & .VARIADIC return "passes a SIMD vector by value and is variadic";
    if function.decl_flags & (.PRIVATE | .PROTECTED | .TEMPLATE) return "passes a SIMD vector by value and no other code can use it";
    if clang_Type_getCXXRefQualifier(clang_getCursorType(cursor)) != .None return "passes a SIMD vector by value and has a reference qualifier";
    if cursor.kind == .Constructor && clang_CXXRecord_isAbstract(clang_getCursorSemanticParent(cursor)) != 0 return "constructs an abstract class";

    return "";
}

// The symbol of the wrapper of `function`, from the name the compiler gives the function itself, so that the module
// and the C++ unit agree and overloads differ.
gm_value_wrapper_symbol :: (function: *Function) -> string {
    cursor := gm_declaration_cursor(cast(*Declaration) function);
    mangled := clang_Cursor_getMangling(cursor);

    defer clang_disposeString(mangled);
    hash: u64 = 0xcbf29ce484222325;

    for to_string(clang_getCString(mangled)) {
        hash ^= cast(u64) it;
        hash *= 0x100000001b3;
    }

    return tprint("jai_byvalue_%_%", gp_current_options().inline_definitions_name, formatInt(hash, base = 16));
}
