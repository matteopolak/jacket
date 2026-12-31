// The C and C++ spelling of a type libclang describes, with the name it declares in its place.
//
// Written from the type's parts and the scopes of its names: `clang_getFullyQualifiedName` gives the text of a type
// alone, and libclang has it only since LLVM 21.
#scope_module

// Writes the declaration of `declarator`, a name or a function's name and parameters, with the type `type`:
// `int (*rows)[3]`. Without a `declarator` it is the type alone. Every name has its scopes, and `::` in front of them
// when `global`.
append_native_declaration :: (builder: *String_Builder, type: CXType, declarator := "", global := false) {
    text := native_declaration(type, declarator, global);

    if !text {
        log_error("Bindings_Generator: could not write the native type %\n", taken_text(clang_getTypeSpelling(type)));
        builder.failed = true;
        return;
    }

    append(builder, text);
}

// The namespaces and classes around a name, as `Outer::Inner::`.
append_native_scope :: (builder: *String_Builder, scope: CXCursor) {
    if scope.kind == .TranslationUnit || clang_Cursor_isNull(scope) != 0 return;

    append_native_scope(builder, clang_getCursorSemanticParent(scope));

    name := taken_text(clang_getCursorSpelling(scope));
    // `extern "C++" { ... }` is a scope without a name.
    if name && (scope.kind == .Namespace || is_native_class(scope)) print_to_builder(builder, "%::", name);
}

#scope_file
#import "Basic";

// The text of a declaration, in temporary storage. It is empty for a type that cannot be written.
native_declaration :: (type: CXType, declarator: string, global: bool, outer_qualifiers := "") -> string {
    qualifiers := ifx outer_qualifiers then outer_qualifiers else native_qualifiers(type);
    shown, kind := native_shape(type);

    if kind == {
        case .Elaborated; return native_declaration(clang_Type_getNamedType(shown), declarator, global, qualifiers);
        case .Pointer; return native_pointer(shown, tprint("*%", qualifiers), declarator, global);
        case .BlockPointer; return native_pointer(shown, tprint("^%", qualifiers), declarator, global);
        case .LValueReference; return native_pointer(shown, "&", declarator, global);
        case .RValueReference; return native_pointer(shown, "&&", declarator, global);
        // The element type libclang gives is without the qualifiers of the array, which are the element's.
        case .ConstantArray; return native_declaration(clang_getArrayElementType(shown), tprint("%[%]", declarator, clang_getArraySize(shown)), global, qualifiers);
        case .IncompleteArray; return native_declaration(clang_getArrayElementType(shown), tprint("%[]", declarator), global, qualifiers);
        case .FunctionProto; return native_function(shown, declarator, global);
        case;
    }

    name := native_name(shown, global);
    if !name return "";

    return tprint("%1%2%3%4%5", qualifiers, ifx qualifiers then " " else "", name, ifx declarator then " " else "", declarator);
}

// The type to read the parts of `type` from, and what it is: a sugared type, such as one in parentheses, is what it
// stands for. A function keeps its own, whose parameters have the names the header gives their types.
native_shape :: (type: CXType) -> CXType, CXTypeKind {
    if type.kind == .Elaborated return type, type.kind;
    if type.kind == .Typedef && native_typedef_has_path(type) return type, type.kind;

    canonical := clang_getCanonicalType(type);

    return ifx canonical.kind == .FunctionProto || canonical.kind == type.kind then type else canonical, canonical.kind;
}

// `sigil` is the `*`, with its qualifiers, or the `&` of the pointer `type`.
native_pointer :: (type: CXType, sigil: string, declarator: string, global: bool) -> string {
    qualified := sigil[sigil.count - 1] != #char "*" && sigil[sigil.count - 1] != #char "^" && sigil[sigil.count - 1] != #char "&";
    inner := tprint("%1%2%3", sigil, ifx qualified && declarator then " " else "", declarator);
    pointee := clang_getPointeeType(type);
    _, kind := native_shape(pointee);

    // The brackets or parameters behind a name bind closer than the `*` in front of it.
    if kind == .ConstantArray || kind == .IncompleteArray || kind == .FunctionProto inner = tprint("(%)", inner);

    return native_declaration(pointee, inner, global);
}

native_function :: (type: CXType, declarator: string, global: bool) -> string {
    text: String_Builder;
    text.allocator = temp;
    count := clang_getNumArgTypes(type);

    print_to_builder(*text, "%(", declarator);

    for 0..count - 1 {
        if it append(*text, ", ");

        parameter := native_declaration(clang_getArgType(type, cast(u32) it), "", global);
        if !parameter return "";

        append(*text, parameter);
    }

    if clang_isFunctionTypeVariadic(type) != 0 append(*text, ifx count > 0 then ", ..." else "...");
    else if count <= 0 append(*text, "void");

    append(*text, ")");
    if clang_getExceptionSpecificationType(type) == xx CXCursor_ExceptionSpecificationKind.BasicNoexcept append(*text, " noexcept");

    convention := clang_getFunctionTypeCallingConv(type);

    if convention == {
        case .Default; #through;
        case .C;
        case .X86StdCall; append(*text, " __attribute__((stdcall))");
        case .X86FastCall; append(*text, " __attribute__((fastcall))");
        case .X86ThisCall; append(*text, " __attribute__((thiscall))");
        case .X86VectorCall; append(*text, " __attribute__((vectorcall))");
        case .AArch64VectorCall; append(*text, " __attribute__((aarch64_vector_pcs))");
        case .X86_64SysV; append(*text, " __attribute__((sysv_abi))");
        case .Win64; append(*text, " __attribute__((ms_abi))");
        case; return "";
    }

    return native_declaration(clang_getResultType(type), builder_to_string(*text, allocator = temp), global);
}

// The name of a type that has no parts, with its scopes.
native_name :: (type: CXType, global: bool) -> string {
    declared := type.kind == .Typedef || type.kind == .Record || type.kind == .Enum;
    start := ifx declared && global then "::" else "";

    // The spelling of a canonical type has its scopes and the arguments of a template, and not the `class` a header
    // may write in front of the name.
    if type.kind != .Typedef return tprint("%1%2", start, taken_text(clang_getTypeSpelling(clang_getUnqualifiedType(clang_getCanonicalType(type)))));

    declaration := clang_getTypeDeclaration(type);
    text: String_Builder;
    text.allocator = temp;

    append(*text, start);
    append_native_scope(*text, clang_getCursorSemanticParent(declaration));
    append(*text, taken_text(clang_getCursorSpelling(declaration)));

    return builder_to_string(*text, allocator = temp);
}

// Whether the scopes of a typedef are written as they are named. Those of one inside a template need its arguments too.
native_typedef_has_path :: (type: CXType) -> bool {
    scope := clang_getCursorSemanticParent(clang_getTypeDeclaration(type));

    while clang_Cursor_isNull(scope) == 0 && scope.kind != .TranslationUnit {
        if scope.kind == .ClassTemplate || scope.kind == .ClassTemplatePartialSpecialization return false;
        if is_native_class(scope) && clang_Type_getNumTemplateArguments(clang_getCursorType(scope)) >= 0 return false;

        scope = clang_getCursorSemanticParent(scope);
    }

    return clang_Cursor_isNull(scope) == 0;
}

is_native_class :: (cursor: CXCursor) -> bool {
    return cursor.kind == .StructDecl || cursor.kind == .ClassDecl || cursor.kind == .UnionDecl;
}

// `const`, `volatile` and `restrict`, those that `type` has.
native_qualifiers :: (type: CXType) -> string {
    text := "";

    if clang_isConstQualifiedType(type) != 0 text = "const";
    if clang_isVolatileQualifiedType(type) != 0 text = tprint("%1%2volatile", text, ifx text then " " else "");
    if clang_isRestrictQualifiedType(type) != 0 text = tprint("%1%2__restrict", text, ifx text then " " else "");

    return text;
}

// A copy of `native` in temporary storage; `native` is given back to libclang.
taken_text :: (native: CXString) -> string {
    defer clang_disposeString(native);
    return copy_temporary_string(to_string(clang_getCString(native)));
}
