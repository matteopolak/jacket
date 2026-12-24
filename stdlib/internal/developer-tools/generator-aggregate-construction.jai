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

// The values of the array `cur`, of the type `native`. C leaves out the last ones when they are zero.
gm_array_expression :: (cur: CXCursor, native: CXType, children: [] CXCursor) -> *Expression {
    session := gm_current_session();
    values: [..] *Expression;

    defer array_free(values);

    for child: children {
        value := gm_build_element(child, cur);
        if !value return null;
        array_add(*values, value);
    }

    count := clang_getArraySize(native);

    if values.count < count {
        element := clang_getCanonicalType(clang_getArrayElementType(native));

        if element.kind == .Record || element.kind == .ConstantArray {
            gm_construction_error("an array of records or arrays needs all its values in the initializer");
            return null;
        }

        zero := Generator_Session.new_owned(session, Literal);
        zero.literal_kind = ifx element.kind == .Pointer then .NULL else .INTEGER;
        fill_location(*zero.location, cur);

        while values.count < count array_add(*values, cast(*Expression) zero);
    }

    result := Generator_Session.new_owned(session, Struct_Literal);
    result.is_array = true;
    result.values = Generator_Session.copy_array(session, values);

    return cast(*Expression) result;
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
