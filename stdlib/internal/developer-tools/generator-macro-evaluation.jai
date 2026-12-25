#scope_module
#import "Basic";

gm_probe_type_supported :: (native: CXType, depth := 0) -> bool {
    native := native;

    if depth >= 64 return false;

    native = clang_getCanonicalType(native);
    // A scalar enum payload can use its canonical integer representation.
    // A nested enum would make the generic pointer constructor register a
    // declaration from the temporary TU, so that nominal shape is unsupported.
    if native.kind == .Enum return depth == 0 && gm_probe_type_supported(clang_getEnumDeclIntegerType(clang_getTypeDeclaration(native)), depth + 1);
    if native.kind == .Pointer return gm_probe_type_supported(clang_getPointeeType(native), depth + 1);

    if native.kind == .ConstantArray {
        element := clang_getCanonicalType(clang_getArrayElementType(native));
        return (element.kind == .Char_S || element.kind == .Char_U) && clang_getArraySize(native) > 0;
    }

    if native.kind == .Int128 || native.kind == .UInt128 return false;

    return gm_scalar_slot(gm_active_generator(), native) != null;
}

gm_macro_probe_input_valid :: (input: *Generator_Session.Parse_Input) -> bool {
    if !input || input.filename.count <= 0 || !input.filename.data ||
       input.arguments.count < 0 || input.arguments.count > 0x7fffffff ||
       (input.arguments.count > 0 && !input.arguments.data) ||
       input.overlays.count < 0 || input.overlays.count > 0xffffffff ||
       (input.overlays.count > 0 && !input.overlays.data) {
        log_error("Bindings_Generator: macro evaluation requires an exact valid native parse-input receipt\n");
        return false;
    }

    return true;
}

// available=false preserves pending validation; supported=false with available
// true describes an actual unrepresentable/unevaluable expression.
// Whether the last macro evaluated has a pointer type, even when its value cannot be read, as a cast of a small
// integer to a procedure type such as `SIG_IGN` does.
gm_macro_probe_is_pointer: bool;
// Whether the operators of the last macro evaluated give its value in Jai as well.
gm_macro_probe_is_exact: bool;

gm_evaluate_macro_declaration :: (declaration: *Declaration) -> literal: *Literal, type: *CType, available: bool, supported: bool {
    gm_macro_probe_is_pointer = false;
    generator := gm_active_generator();
    session := gm_current_session();

    if !generator || !session return null, null, false, false;

    if session.failed {
        log_error("Bindings_Generator: macro evaluation ownership transaction has already failed\n");
        return null, null, false, false;
    }

    if !declaration || declaration.kind != .MACRO_DEFINITION || declaration.name.count <= 0 || !declaration.name.data {
        log_error("Bindings_Generator: macro evaluation requires a named canonical macro declaration\n");
        return null, null, false, false;
    }

    if !generator.clang_index || !generator.translation_unit {
        log_error("Bindings_Generator: macro evaluation requires a live canonical native index and translation unit\n");
        return null, null, false, false;
    }

    if !gm_macro_probe_input_valid(session.parse_input) return null, null, false, false;

    #if #exists(binding_open_evaluation_probe) {
        unit, cursor, available, supported := binding_open_evaluation_probe(session.parse_input, declaration.name);

        defer if unit && !binding_probe_unit_is_shared(unit) clang_disposeTranslationUnit(unit);
        if !available || !supported return null, null, available, supported;

        if !unit || clang_Cursor_isNull(cursor) != 0 {
            log_error("Bindings_Generator: native evaluation probe did not supply a live result cursor\n");
            return null, null, false, false;
        }

        native := clang_getCanonicalType(clang_getCursorType(cursor));

        gm_macro_probe_is_pointer = native.kind == .Pointer;
        if native.kind == .Record gm_initializer_defaults(cursor, native);
        if !gm_probe_type_supported(native) return null, null, true, false;

        value := gm_native_literal(cursor, clang_getNullCursor(), false);
        if !value return null, null, true, false;
        if native.kind == .Enum native = clang_getEnumDeclIntegerType(clang_getTypeDeclaration(native));

        converted := gm_build_type(native, cursor, false, 0);
        if !converted return null, null, true, false;

        value.location = declaration.location;
        gm_macro_probe_is_exact = gm_initializer_is_exact(cursor);

        return value, converted, true, true;
    } else {
        log_error("Bindings_Generator: macro evaluation requires the tooling-owned native evaluation probe\n");
        return null, null, false, false;
    }
}

// Whether the expression that initializes the variable `cursor` means in Jai what it means in C, its casts written too.
gm_initializer_is_exact :: (cursor: CXCursor) -> bool {
    children := native_children(cursor);

    defer array_free(children);
    // The variable's `__typeof__` names the macro as well; its value comes last.
    for < children if clang_isExpression(it.kind) != 0 return gm_arithmetic_is_exact(it, true);

    return true;
}

// A record-valued macro such as `#define POINT_INIT ((Point) { 1, 2 })` sets the members of its record: each initializer
// becomes the default of the member in that place, when the options ask for it. `cursor` is the macro's value in the probe.
gm_initializer_defaults :: (cursor: CXCursor, native: CXType) {
    options := gm_active_options();
    generator := gm_active_generator();

    if !options || !generator || !options.member_defaults_from_initializer_macros return;

    spelling := clang_getCursorSpelling(clang_getTypeDeclaration(native));

    defer clang_disposeString(spelling);
    name := to_string(clang_getCString(spelling));
    existing: *Declaration;

    for generator.global_scope.members if it && it.kind == .STRUCT && it.name == name existing = it;
    if !existing return;

    list, has_list := gm_find_initializer_list(cursor, 0);
    if !has_list return;

    expression := gm_build_expression(list, cursor);
    if !expression || expression.kind != .STRUCT_LITERAL return;

    gm_apply_initializer_defaults(cast(*Struct) existing, cast(*Struct_Literal) expression);
}

// The initializer list that `cursor`'s value is, through the parentheses, casts and compound literal around it.
gm_find_initializer_list :: (cursor: CXCursor, depth: int) -> CXCursor, bool {
    if cursor.kind == .InitListExpr return cursor, true;
    if depth > 8 return cursor, false;

    children := native_children(cursor);

    defer array_free(children);

    for child: children {
        if !clang_isExpression(child.kind) && child.kind != .TypeRef continue;

        list, found := gm_find_initializer_list(child, depth + 1);
        if found return list, true;
    }

    return cursor, false;
}

// Sets the members of `record` that have no default to the values of `literal`, in order, skipping the zero ones.
gm_apply_initializer_defaults :: (record: *Struct, literal: *Struct_Literal) {
    index := 0;

    for member: record.declarations {
        if !member || member.kind != .DECLARATION || member.storage_class == .Static || member.bitfield_width > 0 || (member.decl_flags & .IS_METADATA) != 0 continue;
        if index >= literal.values.count break;

        value := gm_default_value(literal.values[index], member.type);

        index += 1;
        if !member.expression && !gm_zero_expression(value) member.expression = value;
    }
}

// `value` as the default of something of `type`: without the parentheses the C initializer had, and a zero for a pointer written `null`.
gm_default_value :: (value: *Expression, type: *CType) -> *Expression {
    value := value;

    for 0..16 {
        if !value || value.kind != .PAREN_EXPRESSION break;
        value = (cast(*Paren_Expression) value).child;
    }

    if !value return null;

    target := strip_type(type, typedefs = true);
    if !target return value;

    if value.kind == .LITERAL && target.pointer_to {
        literal := cast(*Literal) value;
        if (literal.literal_kind == .INTEGER && literal.int_value == 0) || (literal.literal_kind == .UNSIGNED_INTEGER && literal.uint_value == 0) literal.literal_kind = .NULL;
    }

    if value.kind == .STRUCT_LITERAL && target.type_of_struct && !target.pointer_to {
        node := cast(*Struct_Literal) value;
        index := 0;

        for member: target.type_of_struct.declarations {
            if !member || member.kind != .DECLARATION || member.storage_class == .Static || member.bitfield_width > 0 || (member.decl_flags & .IS_METADATA) != 0 continue;
            if index >= node.values.count break;

            node.values[index] = gm_default_value(node.values[index], member.type);
            index += 1;
        }
    }

    return value;
}

// Whether `expression` is a zero the member has already: `0`, `0.`, `NULL`, or a record whose members all are.
gm_zero_expression :: (expression: *Expression) -> bool {
    if !expression return true;

    if expression.kind == .STRUCT_LITERAL {
        for value: (cast(*Struct_Literal) expression).values if !gm_zero_expression(value) return false;
        return true;
    }

    if expression.kind == .PAREN_EXPRESSION return gm_zero_expression((cast(*Paren_Expression) expression).child);
    if expression.kind != .LITERAL return false;

    literal := cast(*Literal) expression;

    if literal.literal_kind == .NULL return true;
    if literal.literal_kind == .INTEGER return literal.int_value == 0;
    if literal.literal_kind == .UNSIGNED_INTEGER return literal.uint_value == 0;
    if literal.literal_kind == .FLOAT return literal.float_value == 0;

    return false;
}
