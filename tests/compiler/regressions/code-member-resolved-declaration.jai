// In code from `compiler_get_nodes` the name after a `.` refers to the member's declaration when the
// compiler knows it: a struct's field or constant, through a type or a variable.
// Ours: how public code follows `S.member` to the declaration it names.

#import "Basic";
#import "Compiler";

S :: struct {
    callback: (index: int, storage := null) -> bool;
    LIMIT :: 5;
    Inner :: struct {
        x: int;
    }
}

value: S;

declaration_of :: (code: Code) -> *Code_Declaration {
    access := compiler_get_nodes(code).(*Code_Binary_Operator);
    assert(access.operator_type == #char ".");
    return access.right.(*Code_Ident).resolved_declaration;
}

check :: () {
    callback := declaration_of(#code S.callback);

    assert(callback && callback.name == "callback");

    header := callback.type_inst.type_valued_expression.(*Code_Procedure_Header);

    assert(header.kind == .PROCEDURE_HEADER);
    assert(header.arguments.count == 2);
    assert(header.arguments[0].name == "index");

    through_value := declaration_of(#code value.callback);

    assert(through_value && through_value.name == "callback");

    limit := declaration_of(#code S.LIMIT);

    assert(limit && limit.name == "LIMIT");

    nested := declaration_of(#code S.Inner.x);

    assert(nested && nested.name == "x");

    // Not a member: nothing to refer to.
    assert(!declaration_of(#code S.missing));
}

#run check();

main :: () {}
