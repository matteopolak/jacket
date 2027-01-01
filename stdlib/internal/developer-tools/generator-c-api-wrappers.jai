#scope_module
#import "Basic";
#import "String";

// A C++ header that restates a C or Objective-C library: namespaces whose members stand for the C names, and classes
// whose methods only send a message to an Objective-C object.

// The C prefix `namespace_prefixes` gives the namespace `cur` is declared in, or "".
gm_namespace_prefix :: (cur: CXCursor) -> string {
    options := gm_active_options();
    if !options || !options.namespace_prefixes.count return "";

    scope := clang_getCursorSemanticParent(cur);

    if cur.kind == .EnumConstantDecl {
        // The values of an unscoped enum belong to the namespace that holds the enum.
        if clang_EnumDecl_isScoped(scope) != 0 return "";
        scope = clang_getCursorSemanticParent(scope);
    }

    while scope.kind == .LinkageSpec || scope.kind == .UnexposedDecl scope = clang_getCursorSemanticParent(scope);

    if scope.kind != .Namespace return "";

    spelling := clang_getCursorSpelling(scope);

    defer clang_disposeString(spelling);
    name := to_string(clang_getCString(spelling));

    for options.namespace_prefixes if it[0] == name return it[1];

    return "";
}

// Whether `cur` is a record of a namespace that stands for a C library. The library has none of its functions.
gm_restates_c_record :: (cur: CXCursor) -> bool {
    return gm_cursor_kind(cur) == .STRUCT && gm_namespace_prefix(cur).count > 0;
}

// Whether `type`, or what it refers to, is an instance of a class template, as `std::function<void()>` is.
gm_is_template_instance :: (native: CXType) -> bool {
    type := clang_getCanonicalType(native);
    if type.kind == .LValueReference || type.kind == .RValueReference type = clang_getCanonicalType(clang_getPointeeType(type));

    return type.kind == .Record && clang_Cursor_isNull(clang_getSpecializedCursorTemplate(clang_getTypeDeclaration(type))) == 0;
}

// Whether the typedef or function `cur` can only be C++, as it names an instance of a class template or takes one.
gm_uses_template_instance :: (cur: CXCursor) -> bool {
    kind := gm_cursor_kind(cur);
    if kind == .TYPEDEF return gm_is_template_instance(clang_getTypedefDeclUnderlyingType(cur));
    if kind != .FUNCTION return false;

    for 0..clang_Cursor_getNumArguments(cur) - 1 if gm_is_template_instance(clang_getCursorType(clang_Cursor_getArgument(cur, cast(u32) it))) return true;

    return false;
}

// Whether `cur`, met at file scope, defines a member of a record or namespace that is already in the model, or left out
// of it, because the header restates a C library.
gm_defines_restated_member :: (cur: CXCursor) -> bool {
    kind := gm_cursor_kind(cur);
    if kind != .FUNCTION && kind != .DECLARATION return false;

    options := gm_active_options();
    if !options || (!options.namespace_prefixes.count && !options.objc_message_wrappers) return false;

    owner := clang_getCursorSemanticParent(cur);
    if gm_cursor_kind(owner) == .STRUCT return gm_restates_c_record(owner) || gm_is_message_wrapper(owner);

    return gm_namespace_prefix(cur).count > 0;
}

// `cur` without the casts, parentheses and copies around it.
gm_inner_expression :: (cur: CXCursor) -> CXCursor {
    result := cur;

    for 0..63 {
        copies := false;

        if result.kind == .CallExpr {
            constructor := clang_getCursorReferenced(result);
            copies = constructor.kind == .Constructor && (clang_CXXConstructor_isCopyConstructor(constructor) != 0 || clang_CXXConstructor_isMoveConstructor(constructor) != 0);
        }

        if !copies && result.kind != .UnexposedExpr && result.kind != .ParenExpr && result.kind != .CStyleCastExpr && result.kind != .CXXReinterpretCastExpr &&
           result.kind != .CXXStaticCastExpr && result.kind != .CXXConstCastExpr && result.kind != .CXXFunctionalCastExpr return result;

        children := native_children(result);

        defer array_free(children);
        inner := clang_getNullCursor();
        for child: children if clang_isExpression(child.kind) != 0 inner = child;

        if clang_Cursor_isNull(inner) != 0 return result;

        result = inner;
    }

    return result;
}

// Whether the variable `cur` gets its value from a call when the program starts. The program that includes the header
// holds such a variable, so a library has no symbol for it and its value is not known here.
gm_is_set_at_startup :: (cur: CXCursor, initializer: CXCursor) -> bool {
    if cur.kind != .VarDecl return false;

    call := gm_inner_expression(initializer);
    if call.kind != .CallExpr return false;

    callee := clang_getCursorReferenced(call);
    if callee.kind != .FunctionDecl && callee.kind != .CXXMethod return false;

    return gm_native_literal(initializer, cur, false) == null;
}

// The text that the variable `cur` refers to passes to `function`, such as a selector's name to `sel_registerName`; "" when
// it is set another way.
gm_registered_name :: (cur: CXCursor, function: string) -> string {
    variable := cur;
    if cur.kind == .DeclRefExpr variable = clang_getCursorReferenced(cur);
    if variable.kind != .VarDecl return "";

    initializer := clang_Cursor_getVarDeclInitializer(variable);
    if clang_Cursor_isNull(initializer) != 0 return "";

    call := gm_inner_expression(initializer);
    if call.kind != .CallExpr || clang_Cursor_getNumArguments(call) != 1 return "";

    spelling := clang_getCursorSpelling(call);

    defer clang_disposeString(spelling);
    if to_string(clang_getCString(spelling)) != function return "";

    literal := gm_inner_expression(clang_Cursor_getArgument(call, 0));
    if literal.kind != .StringLiteral return "";

    text := gm_native_text(clang_getCursorSpelling(literal));
    if text.count < 2 || text[0] != #char "\"" return "";

    return slice(text, 1, text.count - 2);
}

// The record the first base class of `cur` names, or a null cursor. The header writes no declaration for an instance of
// a template, so its bases are read from the template, with the instance's arguments for the template's parameters.
gm_base_record :: (cur: CXCursor) -> CXCursor {
    // Only the definition names the base classes, and `cur` may be another declaration.
    record := clang_getCursorDefinition(cur);
    if clang_Cursor_isNull(record) != 0 return record;

    // A specialization the header writes out lists its own bases.
    template := clang_getSpecializedCursorTemplate(record);
    if clang_Cursor_isNull(template) != 0 || gm_writes_bases(record) return gm_first_base(record, .[]);

    type := clang_getCanonicalType(clang_getCursorType(record));
    arguments: [..] CXType;

    defer array_free(arguments);

    for 0..clang_Type_getNumTemplateArguments(type) - 1 array_add(*arguments, clang_Type_getTemplateArgumentAsType(type, cast(u32) it));

    return gm_first_base(clang_getCursorDefinition(template), arguments);
}

gm_writes_bases :: (record: CXCursor) -> bool {
    children := native_children(record);

    defer array_free(children);

    for children if it.kind == .CXXBaseSpecifier return true;

    return false;
}

// The record the first base that `declaration` writes names, where `arguments` are what its template parameters stand
// for. A base that is another template, given these parameters on, is followed to that template's base.
gm_first_base :: (declaration: CXCursor, arguments: [] CXType, depth := 0) -> CXCursor {
    if depth > 63 || clang_Cursor_isNull(declaration) != 0 return clang_getNullCursor();

    children := native_children(declaration);

    defer array_free(children);

    for child: children if child.kind == .CXXBaseSpecifier {
        base := clang_getCursorType(child);
        argument, is_parameter := gm_template_argument(base, children, arguments);

        if is_parameter return clang_getTypeDeclaration(clang_getCanonicalType(argument));

        named := clang_getTypeDeclaration(base);

        if named.kind == .ClassTemplate {
            passed: [..] CXType;

            defer array_free(passed);

            for 0..clang_Type_getNumTemplateArguments(base) - 1 {
                array_add(*passed, gm_template_argument(clang_Type_getTemplateArgumentAsType(base, cast(u32) it), children, arguments));
            }

            return gm_first_base(clang_getCursorDefinition(named), passed, depth + 1);
        }

        return clang_getTypeDeclaration(clang_getCanonicalType(base));
    }

    return clang_getNullCursor();
}

// What `type` stands for: the argument of the type parameter it names among `children`, which are a template's, and
// true; otherwise `type` itself and false.
gm_template_argument :: (type: CXType, children: [] CXCursor, arguments: [] CXType) -> CXType, bool {
    name := gm_native_text(clang_getTypeSpelling(type));
    parameter := 0;

    for children if it.kind == .TemplateTypeParameter || it.kind == .NonTypeTemplateParameter || it.kind == .TemplateTemplateParameter {
        if it.kind == .TemplateTypeParameter && parameter < arguments.count && gm_native_text(clang_getCursorSpelling(it)) == name {
            return arguments[parameter], true;
        }

        parameter += 1;
    }

    return type, false;
}

// Whether `cur` is a class whose objects are Objective-C objects: `objc_object` is the last of its base classes.
gm_is_message_wrapper :: (cur: CXCursor) -> bool {
    options := gm_active_options();
    if !options || !options.objc_message_wrappers return false;
    if cur.kind != .StructDecl && cur.kind != .ClassDecl return false;

    record := cur;

    for 0..63 {
        record = gm_base_record(record);
        if clang_Cursor_isNull(record) != 0 return false;

        spelling := clang_getCursorSpelling(record);

        defer clang_disposeString(spelling);
        if to_string(clang_getCString(spelling)) == "objc_object" return true;
    }

    return false;
}

gm_scan_class_names :: (generator: *Generator, cur: CXCursor, depth: int) {
    if depth > 128 return;

    children := native_children(cur);

    defer array_free(children);

    for child: children {
        if child.kind == .Namespace || child.kind == .LinkageSpec || child.kind == .UnexposedDecl gm_scan_class_names(generator, child, depth + 1);
        if child.kind != .VarDecl continue;

        name := gm_registered_name(child, "objc_lookUpClass");
        if name array_add(*generator.objc_class_names, name);
    }
}

// Whether the headers look the Objective-C class `name` up in the runtime. A name they do not look up is a protocol's.
gm_is_objc_class_name :: (generator: *Generator, name: string) -> bool {
    if !generator.objc_class_names_read {
        generator.objc_class_names_read = true;
        gm_scan_class_names(generator, clang_getTranslationUnitCursor(generator.translation_unit), 0);
    }

    return array_find(generator.objc_class_names, name);
}

// The call that is all `method` does, and its parameters; a null cursor when it does anything else.
gm_only_call :: (method: CXCursor) -> call: CXCursor, parameters: [..] CXCursor {
    none := clang_getNullCursor();
    parameters: [..] CXCursor;

    definition := clang_getCursorDefinition(method);

    if clang_Cursor_isNull(definition) != 0 return none, parameters;

    parts := native_children(definition);

    defer array_free(parts);
    if !parts.count || parts[parts.count - 1].kind != .CompoundStmt return none, parameters;

    for part: parts if part.kind == .ParmDecl array_add(*parameters, part);

    statements := native_children(parts[parts.count - 1]);

    defer array_free(statements);
    if statements.count != 1 return none, parameters;

    call := statements[0];

    if call.kind == .ReturnStmt {
        returned := native_children(call);

        defer array_free(returned);
        if returned.count != 1 return none, parameters;
        call = returned[0];
    }

    call = gm_inner_expression(call);

    return ifx call.kind == .CallExpr then call else none, parameters;
}

// Whether `method` only calls the method of the same name of a class it inherits from, as `alloc()` calls
// `Object::alloc<T>("T")`.
gm_only_calls_inherited :: (method: CXCursor) -> bool {
    call, parameters := gm_only_call(method);

    defer array_free(parameters);
    if call.kind != .CallExpr return false;

    callee := clang_getCursorReferenced(call);
    if callee.kind != .CXXMethod || gm_cursor_name(callee) != gm_cursor_name(method) return false;

    return clang_equalCursors(clang_getCursorSemanticParent(callee), clang_getCursorSemanticParent(method)) == 0;
}

// What a method of a wrapper class does when it only sends one message with its own parameters: the selector, and the
// class the message goes to, which is "" when it goes to the object itself. The selector is "" for any other method. A
// method that only calls another one of the object, as `init()` calls `Object::init<T>()`, sends what that one sends.
gm_sent_message :: (method: CXCursor, depth := 0) -> selector: string, class_name: string {
    if depth > 8 || (method.kind != .CXXMethod && method.kind != .FunctionTemplate) return "", "";

    call, parameters := gm_only_call(method);

    defer array_free(parameters);
    if call.kind != .CallExpr return "", "";

    count := clang_Cursor_getNumArguments(call);

    if count == 0 && !parameters.count {
        callee := clang_getCursorReferenced(call);
        if callee.kind != .CXXMethod || clang_CXXMethod_isStatic(callee) != 0 return "", "";

        // An instance of a template has its body in the template.
        template := clang_getSpecializedCursorTemplate(callee);
        selector, class_name := gm_sent_message(ifx clang_Cursor_isNull(template) != 0 then callee else template, depth + 1);

        return selector, class_name;
    }

    if count != parameters.count + 2 return "", "";

    for parameter, index: parameters {
        passed := gm_inner_expression(clang_Cursor_getArgument(call, cast(u32) (index + 2)));
        if passed.kind != .DeclRefExpr || clang_equalCursors(clang_getCursorReferenced(passed), parameter) == 0 return "", "";
    }

    receiver := gm_inner_expression(clang_Cursor_getArgument(call, 0));
    class_name := gm_registered_name(receiver, "objc_lookUpClass");
    is_static := clang_CXXMethod_isStatic(method) != 0;

    if is_static && !class_name return "", "";
    if !is_static && receiver.kind != .CXXThisExpr return "", "";

    return gm_registered_name(gm_inner_expression(clang_Cursor_getArgument(call, 1)), "sel_registerName"), class_name;
}

// `type` as an Objective-C method takes it: a C++ `bool` stands for `BOOL`, by itself or behind a pointer.
gm_objc_value_type :: (type: *CType) -> *CType {
    session := gm_current_session();
    if !type || !session return type;

    if type.flags & .BOOL {
        result := Generator_Session.new_owned(session, CType);
        result.hardcoded_jai_string = Generator_Session.copy_text(session, "BOOL");
        result.size = 1;
        result.alignment = 1;

        return result;
    }

    if type.pointer_to {
        pointee := gm_objc_value_type(type.pointer_to);
        if pointee == type.pointer_to return type;

        result := Generator_Session.new_owned(session, CType);
        result.pointer_to = pointee;
        result.size = type.size;
        result.alignment = type.alignment;
        result.flags = type.flags & ~CType.Flags.SHARED;

        return result;
    }

    return type;
}

// Makes `method`, built as the C++ method it is, the Objective-C method `selector` of `record`.
gm_make_objc_method :: (record: *Struct, method: *Function, selector: string, is_class_method: bool) {
    session := gm_current_session();
    signature := method.type.type_of_function;

    method.name = Generator_Session.copy_text(session, selector);
    method.output_name = Generator_Session.copy_text(session, gm_objc_method_name(selector));
    method.foreign_name = Generator_Session.copy_text(session, selector);
    signature.flags &= ~(Function_Type.Flags.CPP_METHOD | .INLINE);
    signature.flags |= ifx is_class_method then Function_Type.Flags.OBJC_CLASS_METHOD else .OBJC_METHOD;
    signature.return_type = gm_objc_value_type(signature.return_type);

    for argument, index: signature.arguments {
        if index == 0 && !is_class_method {
            argument.name = Generator_Session.copy_text(session, "self");
            argument.output_name = Generator_Session.copy_text(session, "self");
            if record.flags & .OBJC_PROTOCOL argument.type = gm_active_generator().type_def_ptr_void;
            else argument.type.flags &= ~CType.Flags.CONST;
        } else argument.type = gm_objc_value_type(argument.type);
    }
}

// The nearest base class of the wrapper `cur` that is written in the headers and not an instance of a template, or a null
// cursor for the class at the root.
gm_wrapper_base :: (cur: CXCursor) -> CXCursor {
    base := gm_base_record(cur);
    while clang_Cursor_isNull(base) == 0 && clang_Cursor_isNull(clang_getSpecializedCursorTemplate(base)) == 0 base = gm_base_record(base);

    if clang_Cursor_isNull(base) != 0 || !gm_is_message_wrapper(base) return clang_getNullCursor();

    return base;
}

// Adds what `record`, the class or protocol of the wrapper `cur`, inherits from. A class that conforms to a protocol also
// inherits from a class, the root one when the wrapper names no other; a protocol inherits from protocols only.
gm_wrapper_parents :: (record: *Struct, cur: CXCursor) {
    is_class := (record.flags & .OBJC_INTERFACE) != 0;

    for gm_active_options().objc_superclasses if it[0] == record.name {
        gm_objc_parent(record, create_empty_struct_type(it[1]), it[1]);
        return;
    }

    nearest: *Struct;
    base := gm_wrapper_base(cur);

    while clang_Cursor_isNull(base) == 0 {
        parent := cast(*Struct) gm_build_declaration(base, clang_getCursorSemanticParent(base), false, true);
        if !parent return;

        parent_is_class := (parent.flags & .OBJC_INTERFACE) != 0;

        if !nearest nearest = parent;

        if parent_is_class {
            if is_class gm_objc_parent(record, parent.type, parent.name);
            break;
        }

        base = gm_wrapper_base(base);
    }

    if nearest && nearest.flags & .OBJC_PROTOCOL gm_objc_parent(record, nearest.type, nearest.name);
}

// Adds to its namespace the class that `cur`, a member of another, is the only declaration of, as in
// `class Layer *layer() const;`: it has no body, and only pointers to it are written.
gm_build_named_class :: (cur: CXCursor) {
    if cur.kind != .ClassDecl && cur.kind != .StructDecl return;
    if clang_Cursor_isNull(clang_getCursorDefinition(cur)) == 0 return;

    scope := clang_getCursorSemanticParent(cur);
    if scope.kind != .Namespace return;

    found, namespace := GM_Table.table_find(*gm_active_generator().declarations_by_cursor, clang_getCanonicalCursor(scope));
    if !found || namespace.kind != .NAMESPACE return;

    declaration := create_declaration(cur, scope, true);
    if declaration gm_append_scope_member(gm_current_session(), *(cast(*Namespace) namespace).declarations, declaration);
}

// Names `methods`, the C++ methods of `record` that it does not have, at the end of its comment.
gm_note_left_out :: (record: *Struct, methods: [] string) {
    if !methods.count return;

    builder: String_Builder;

    defer free_buffers(*builder);
    if record.comment.text print_to_builder(*builder, "%\n//\n", record.comment.text);

    append(*builder, "// The C++ class has these methods too, which do more than send a message:");
    for methods print_to_builder(*builder, "\n// - `%`", it);

    text := builder_to_string(*builder);

    defer free(text);
    record.comment.text = Generator_Session.copy_text(gm_current_session(), text);
}

// Fills `record`, the Objective-C class or protocol that the C++ class `cur` stands for: what it inherits from and the
// methods that send a message. The rest of a wrapper class is C++ that calls those, which its comment names.
gm_build_message_wrapper :: (record: *Struct, cur: CXCursor) {
    session := gm_current_session();

    gm_wrapper_parents(record, cur);

    children := native_children(cur);

    defer array_free(children);

    left_out: [..] string;

    defer array_free(left_out);

    for child: children {
        gm_build_named_class(child);

        selector, class_name := gm_sent_message(child);
        if !selector && (child.kind == .CXXMethod || child.kind == .FunctionTemplate) && !gm_only_calls_inherited(child) {
            display := clang_getCursorDisplayName(child);

            defer clang_disposeString(display);
            array_add(*left_out, Generator_Session.copy_text(session, to_string(clang_getCString(display))));
        }

        if !selector || (class_name && class_name != record.name) continue;

        is_class_method := class_name.count > 0;
        repeated := false;

        // Overloads of one method send the same message.
        for other: record.declarations {
            if other.kind != .FUNCTION || other.foreign_name != selector continue;
            if ((other.type.type_of_function.flags & .OBJC_CLASS_METHOD) != 0) == is_class_method repeated = true;
        }

        if repeated continue;

        method := create_function(child, cur);
        if !method continue;

        gm_make_objc_method(record, method, selector, is_class_method);
        Generator_Session.append_owned(session, *record.declarations, cast(*Declaration) method);
    }

    gm_note_left_out(record, left_out);
}

// The typedef whose name an unnamed enum has, as in `using Usage = unsigned long; enum : Usage { ... };`: the one that is
// its integer type and that ends where the enum starts. A null cursor when there is none.
gm_enum_typedef :: (cur: CXCursor) -> CXCursor {
    none := clang_getNullCursor();
    if cur.kind != .EnumDecl return none;

    native := clang_getEnumDeclIntegerType(cur);
    if native.kind == .Elaborated native = clang_Type_getNamedType(native);
    if native.kind != .Typedef return none;

    alias := clang_getTypeDeclaration(native);
    if clang_equalCursors(clang_getCursorSemanticParent(alias), clang_getCursorSemanticParent(cur)) == 0 return none;

    file, enum_file: CXFile;
    alias_start, alias_end, enum_start: u32;
    extent := clang_getCursorExtent(alias);

    clang_getExpansionLocation(clang_getRangeStart(extent), *file, null, null, *alias_start);
    clang_getExpansionLocation(clang_getRangeEnd(extent), null, null, null, *alias_end);
    clang_getExpansionLocation(clang_getRangeStart(clang_getCursorExtent(cur)), *enum_file, null, null, *enum_start);

    if file != enum_file return none;
    // One macro wrote both.
    if alias_start == enum_start return alias;

    source := gm_file_contents(gm_active_generator().translation_unit, file);

    if !source.data || enum_start < alias_end || enum_start > source.count return none;

    for cast(s64) alias_end..cast(s64) enum_start - 1 if source[it] != #char ";" && !gm_comment_space(source[it]) return none;

    return alias;
}

// The alignment `type` has when nothing packs it.
gm_natural_alignment :: (type: *CType) -> s64 {
    underlying := gm_underlying(type);
    if !underlying return 0;
    if underlying.array_element_type return gm_natural_alignment(underlying.array_element_type);
    if underlying.type_of_struct return underlying.type_of_struct.type.alignment;

    return underlying.alignment;
}

// Gives a packed `record` the alignment of its members when that moves none of them and keeps the record's size, so that
// it is the record a C header declares without packing.
gm_align_packed_record :: (record: *Struct) {
    alignment := record.type.alignment;
    end: s64;

    for member: record.declarations {
        type := member.type;
        unnamed := member.kind == .STRUCT && ((cast(*Struct) member).flags & .IS_ANON) != 0;

        if !type || (member.kind != .DECLARATION && !unnamed) continue;
        if member.bitfield_width >= 0 return;

        natural := gm_natural_alignment(type);
        if natural < 1 return;

        offset := ifx record.flags & .IS_UNION then 0 else (end + natural - 1) / natural * natural;

        if member.kind == .DECLARATION {
            if member.bit_offset_in_parent != offset * 8 return;
            member.field_alignment = natural;
        }

        end = max(end, offset + type.size);
        alignment = max(alignment, natural);
    }

    if alignment <= record.type.alignment || (end + alignment - 1) / alignment * alignment != record.type.size return;

    record.type.alignment = alignment;
}

// A function or variable of a prefixed namespace can repeat one the headers declare at file scope under the C name. One of
// them is written: the namespace's, unless it is a function whose signature is not the C function's. The namespace's
// function is the one that names the parameters.
gm_drop_restated_declarations :: (generator: *Generator) {
    options := gm_active_options();
    if !options || !options.namespace_prefixes.count return;

    restated: [..] *Declaration;

    defer array_free(restated);

    for member: generator.global_scope.members {
        if member.kind != .NAMESPACE continue;

        for declaration: (cast(*Namespace) member).declarations {
            if declaration.kind != .FUNCTION && declaration.kind != .DECLARATION continue;

            for other: generator.global_scope.members {
                if other.kind != declaration.kind || other.name != declaration.name || (other.decl_flags & .OMIT_FROM_OUTPUT) != 0 continue;

                differs := declaration.kind == .FUNCTION && !functions_are_equivalent(cast(*Function) other, cast(*Function) declaration);
                if differs declaration.decl_flags |= .OMIT_FROM_OUTPUT;
                else array_add(*restated, other);
            }
        }
    }

    for restated it.decl_flags |= .OMIT_FROM_OUTPUT;
}
