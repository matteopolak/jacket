#scope_module
#import "Basic";

gm_aggregate_expression :: (cur: CXCursor, children: [] CXCursor) -> *Expression {
    session := gm_current_session();
    if !session return null;

    native := clang_getCanonicalType(clang_getCursorType(cur));
    if native.kind == .ConstantArray return gm_array_expression(cur, native, children);

    type := gm_build_type(clang_getCursorType(cur), cur, true, 0);
    underlying := gm_underlying(type);

    if !underlying || !underlying.type_of_struct {
        gm_construction_error("aggregate initializer requires a represented record type");
        return null;
    }

    values: [..] *Expression;

    if underlying.template_instantiation_params.count > 0 {
        gm_construction_error("template aggregate initializers require complete instantiated type-name rendering");
        return null;
    }

    defer array_free(values);

    names: [..] string;

    defer array_free(names);

    for child: children {
        designated, name, written := gm_designated_value(child);
        if !designated return null;

        value := gm_build_element(written, cur);
        if !value return null;

        array_add(*values, value);
        if name array_add(*names, name);
    }

    if names && names.count != values.count {
        gm_construction_error("an initializer that names only some of its members is not supported");
        return null;
    }

    result := Generator_Session.new_owned(session, Struct_Literal);
    result.kind = .STRUCT_LITERAL;
    result.type_name = Generator_Session.copy_text(session, gm_name(cast(*Declaration) underlying.type_of_struct));
    result.values = Generator_Session.copy_array(session, values);
    result.member_names = Generator_Session.copy_array(session, names);

    return cast(*Expression) result;
}

// The values of the array `cur`, of the type `native`. One that the header does not give is zero.
gm_array_expression :: (cur: CXCursor, native: CXType, children: [] CXCursor) -> *Expression {
    session := gm_current_session();
    element := clang_getCanonicalType(clang_getArrayElementType(native));
    values: [..] *Expression;

    defer array_free(values);
    array_resize(*values, clang_getArraySize(native));

    position := 0;

    for child: children {
        ok, place, written := gm_element_place(child, position);
        if !ok return null;

        value := gm_build_element(written, cur);
        if !value return null;

        // `0` and `NULL` are the null pointer in C.
        if element.kind == .Pointer && gm_zero_expression(value) value = gm_zero_element(session, element, cur);

        if place < 0 || place >= values.count {
            gm_construction_error("an array initializer has more values than the array");
            return null;
        }

        values[place] = value;
        position = place + 1;
    }

    for *values if !it.* {
        if element.kind == .Record || element.kind == .ConstantArray {
            gm_construction_error("an array of records or arrays needs all its values in the initializer");
            return null;
        }

        it.* = gm_zero_element(session, element, cur);
    }

    return gm_array_literal(session, values);
}

// The characters and the zeros after them of an array that a string initializes.
gm_string_array_expression :: (cur: CXCursor, variable: CXCursor) -> *Expression {
    session := gm_current_session();
    native := clang_getCanonicalType(clang_getCursorType(variable));
    element := clang_getCanonicalType(clang_getArrayElementType(native));
    units, ok := gm_string_units(cur);

    defer array_free(units);

    if !ok {
        gm_construction_error("a string whose characters libclang does not give is not supported");
        return null;
    }

    values: [..] *Expression;

    defer array_free(values);

    for 0..clang_getArraySize(native) - 1 {
        unit := ifx it < units.count then units[it] else 0;
        // A plain `char` is written as a `u8`.
        if element.kind == .SChar && unit > 0x7f unit -= 0x100;

        character := Generator_Session.new_owned(session, Literal);
        character.literal_kind = .INTEGER;
        character.int_value = unit;
        fill_location(*character.location, cur);
        array_add(*values, cast(*Expression) character);
    }

    return gm_array_literal(session, values);
}

gm_array_literal :: (session: *Generator_Session.Session, values: [] *Expression) -> *Expression {
    result := Generator_Session.new_owned(session, Struct_Literal);
    result.is_array = true;
    result.values = Generator_Session.copy_array(session, values);

    return cast(*Expression) result;
}

gm_zero_element :: (session: *Generator_Session.Session, element: CXType, cur: CXCursor) -> *Expression {
    zero := Generator_Session.new_owned(session, Literal);
    zero.literal_kind = ifx element.kind == .Pointer then .NULL else .INTEGER;
    fill_location(*zero.location, cur);

    return cast(*Expression) zero;
}

// Where in its array the value `cur` goes, and the value: `[2] = value` names the place, and any other is the `next` one.
gm_element_place :: (cur: CXCursor, next: s64) -> ok: bool, place: s64, value: CXCursor {
    if cur.kind != .UnexposedExpr return true, next, cur;

    children := native_children(cur);

    defer array_free(children);
    // Only a designated value has more than the one expression that a conversion has.
    if children.count < 2 return true, next, cur;

    evaluated := clang_Cursor_Evaluate(children[0]);

    defer if evaluated clang_EvalResult_dispose(evaluated);

    if children.count != 2 || !evaluated || clang_EvalResult_getKind(evaluated) != .Int {
        gm_construction_error("a designator of a range or of more than one place is not supported");
        return false, 0, cur;
    }

    return true, clang_EvalResult_getAsLongLong(evaluated), children[1];
}

// One value of the initializer list `list`.
gm_build_element :: (cur: CXCursor, list: CXCursor) -> *Expression {
    // libclang gives no value for a string without the declaration it initializes.
    if cur.kind == .StringLiteral {
        gm_construction_error("a string in an initializer list is not supported");
        return null;
    }

    return gm_build_expression(cur, list);
}

// The member that `cur` names and the value it gives it, for `.member = value`. "" and `cur` itself for a value that names
// none. False, with an error, for a designator that is no single member.
gm_designated_value :: (cur: CXCursor) -> ok: bool, name: string, value: CXCursor {
    if cur.kind != .UnexposedExpr return true, "", cur;

    children := native_children(cur);

    defer array_free(children);
    if children.count < 2 || children[0].kind != .MemberRef return true, "", cur;

    if children.count != 2 {
        gm_construction_error("a designator of more than one member is not supported");
        return false, "", cur;
    }

    return true, gm_native_text(clang_getCursorSpelling(children[0])), children[1];
}
