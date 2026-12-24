#scope_module
#import "Basic";

modifiers_options :: () -> *Generate_Bindings_Options {
    options := Generator_Context.active_options();
    assert(options != null, "Bindings_Generator: active options required");
    return cast(*Generate_Bindings_Options) options;
}

modifiers_generator :: () -> *Generator {
    generator := Generator_Context.active_generator();
    assert(generator != null, "Bindings_Generator: active generator required");
    return cast(*Generator) generator;
}

modifiers_add_access :: (decl: *Declaration, cur: CXCursor) {
    access := clang_getCXXAccessSpecifier(cur);
    if access == .CXXProtected decl.decl_flags |= .PROTECTED;
    if access == .CXXPrivate decl.decl_flags |= .PRIVATE;
}

modifiers_has_valist :: (func: *Function) -> bool {
    for argument: func.type.type_of_function.arguments {
        if is_va_list(argument.type) return true;
    }

    return false;
}

modifiers_type_flags :: (t: *CType, flags: CType.Flags) -> *CType {
    result := t;

    if t.flags & .SHARED {
        result = New(CType);
        result.* = t.*;
        result.flags &= ~CType.Flags.SHARED;
    }

    result.flags |= flags;

    return result;
}

modifiers_calling_convention :: (builder: *String_Builder, type: *Function_Type, assume_foreign: bool) {
    if type.flags & .OBJC_METHOD return;
    if type.flags & .CPP_METHOD append(builder, " #cpp_method");
    else if !assume_foreign append(builder, " #c_call");

    result := find_underlying_type(type.return_type);
    if !result || is_void_type(result) || !result.type_of_struct return;

    flags := result.type_of_struct.flags;
    non_pod: bool;

    if modifiers_options().os == .WINDOWS non_pod = (flags & .HAS_CONSTRUCTOR) != 0;
    else non_pod = (flags & (.HAS_MOVE_CONSTRUCTOR | .HAS_COPY_CONSTRUCTOR | .HAS_DESTRUCTOR)) != 0;
    if non_pod append(builder, " #cpp_return_type_is_non_pod");
}

// Whether C++ says that nothing may call `func` (`= delete`). It has no symbol.
gm_is_deleted :: (func: *Function) -> bool {
    cursor := gm_declaration_cursor(cast(*Declaration) func);

    if clang_CXXMethod_isDeleted(cursor) != 0 return true;
    if cursor.kind != .FunctionDecl || clang_getCursorAvailability(cursor) != .NotAvailable return false;

    // An attribute also makes a function unavailable, everywhere or on some systems.
    everywhere: s32;
    systems := clang_getCursorPlatformAvailability(cursor, null, null, *everywhere, null, null, 0);

    return !everywhere && !systems;
}

// Whether no C++ outside the class can have the compiler write the inline function `func`: it is private or protected, a
// constructor of a class with no objects of its own, a member of a template, variadic, or `static`. A trivial constructor
// or destructor has no code. Neither can it for one the headers declare and never define.
gm_has_no_definition_to_keep :: (func: *Function) -> bool {
    cursor := gm_declaration_cursor(cast(*Declaration) func);
    if clang_Cursor_isNull(cursor) != 0 return true;

    if func.decl_flags & (.PRIVATE | .PROTECTED | .TEMPLATE) return true;
    // An inline function is defined wherever it is used, so one the headers never define cannot be used.
    if clang_Cursor_isNull(clang_getCursorDefinition(cursor)) != 0 return true;
    // Every file that includes the header has a `static` function of its own.
    if cursor.kind == .FunctionDecl && func.storage_class == .Static return true;
    if func.type.type_of_function.flags & .VARIADIC || clang_Type_getCXXRefQualifier(clang_getCursorType(cursor)) != .None return true;

    parent := clang_getCursorSemanticParent(cursor);
    if clang_Type_getNumTemplateArguments(clang_getCursorType(parent)) > 0 return true;
    if cursor.kind == .Constructor && clang_CXXRecord_isAbstract(parent) != 0 return true;

    return clang_CXXMethod_isDefaulted(cursor) != 0 && clang_isPODType(clang_getCursorType(parent)) != 0;
}

// Whether `func` is a `template <>` of a function template. It shares its name, and often its whole signature, with the
// template's other specializations, so neither a program nor other C++ can name it without the template arguments.
gm_specializes_function_template :: (func: *Function) -> bool {
    cursor := gm_declaration_cursor(cast(*Declaration) func);
    if cursor.kind != .FunctionDecl && cursor.kind != .CXXMethod return false;

    specialized := clang_getSpecializedCursorTemplate(cursor);
    return clang_Cursor_isNull(specialized) == 0 && specialized.kind == .FunctionTemplate;
}

modifiers_check_omission :: (func: *Function) {
    options := modifiers_options();
    flags := func.type.type_of_function.flags;
    reason: string;

    if gm_is_deleted(func) {
        reason = "deleted function";
    } else if gm_specializes_function_template(func) {
        reason = "specialization of a function template";
    } else if func.decl_flags & .PRIVATE && !(func.flags & .VIRTUAL) {
        reason = "private function";
    } else if options.strip_flags & .FUNCTIONS_WITH_VALIST && function_has_a_valist_arg(func) {
        reason = "va_list parameter";
    } else if options.strip_flags & .SYMBOLS_WITH_UNKNOWN_FOREIGN_LIBS && !(func.flags & (.VIRTUAL | .PURE_VIRTUAL)) && !(flags & .OBJC_METHOD) && function_is_missing_foreign_library(func) {
        reason = "missing foreign library";
    } else if options.strip_flags & .INLINED_FUNCTIONS && flags & .INLINE {
        reason = "inline function";
    } else if options.inline_definitions_name && flags & .INLINE && !(func.flags & (.VIRTUAL | .PURE_VIRTUAL)) && gm_has_no_definition_to_keep(func) {
        reason = "inline function that no other code can use";
    } else if !(func.flags & (.VIRTUAL | .PURE_VIRTUAL)) && gm_signature_holds_vector(func.type.type_of_function) {
        reason = gm_value_wrapper_refusal(func);
    }

    if !reason return;

    func.decl_flags |= .OMIT_FROM_OUTPUT;
    modifiers_generator().counts.stripped += 1;
    if options.log_stripped_declarations log("Bindings_Generator: omitted %: %\n", func.name, reason);
}
