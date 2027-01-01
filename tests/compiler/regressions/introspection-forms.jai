// What a metaprogram reads of operators, macros, `using`, lambdas and procedure pointers.
// Cites: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:126]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
#import "Basic";

Vec :: struct { x, y: int; }
operator + :: (a: Vec, b: Vec) -> Vec { return .{a.x + b.x, a.y + b.y}; }
operator * :: (a: Vec, k: int) -> Vec #symmetric { return .{a.x * k, a.y * k}; }
operator [] :: (a: Vec, i: int) -> int { return ifx i == 0 then a.x else a.y; }
operator == :: (a: Vec, b: Vec) -> bool { return a.x == b.x && a.y == b.y; }

Base :: struct { id: int; tag: string; }
Derived :: struct { using #as base: Base; extra: float; }

twice :: (x: $T) -> T #expand { result := x; return result + result; }
wrap :: (body: Code) #expand { before := 1; #insert body; }
show :: (using d: *Derived) -> int { return id; }
apply :: (f: (int) -> int, v: int) -> int { return f(v); }
inc :: (v: int) -> int { return v + 1; }

calls :: () {
    a: Vec = .{1, 2};
    sum := a + a;
    scaled := 3 * a;
    second := a[1];
    differs := a != a;
    a += sum;
    one := twice(4);
    {
        two := twice(1.5);
    }
    wrap(#code { z := 2; });
    derived: Derived;
    shown := show(*derived);
    tagged := derived.tag;
    pointer := inc;
    through := pointer(1);
    minus := (k: int) -> int { return k - 1; };
    applied := apply(minus, 9);
    {
        using derived;
        from_using := id;
    }
}

check :: () {
    calls();
    assert(twice(4) == 8 && twice(1.5) == 3);
}
#run check();

main :: () { check(); }
JAI

describe :: (node: *Code_Node) -> string {
    if !node return "null";

    builder: String_Builder;

    if node.kind == {
        case .IDENT;
            append(*builder, (cast(*Code_Ident) node).name);
        case .LITERAL;
            literal := cast(*Code_Literal) node;

            if literal.value_type == .NUMBER print_to_builder(*builder, "%", literal._s64);
            else print_to_builder(*builder, "%", literal.value_type);
        case .BINARY_OPERATOR;
            node_op := cast(*Code_Binary_Operator) node;

            print_to_builder(*builder, "(% ", cast(u32) node_op.operator_type);
            describe_into(*builder, node_op.left);
            append(*builder, " ");
            describe_into(*builder, node_op.right);
            append(*builder, ")");
        case .UNARY_OPERATOR;
            node_op := cast(*Code_Unary_Operator) node;

            print_to_builder(*builder, "(% ", cast(u32) node_op.operator_type);
            describe_into(*builder, node_op.subexpression);
            append(*builder, ")");
        case;
            print_to_builder(*builder, "%", node.kind);
    }

    return builder_to_string(*builder);
}

describe_into :: (builder: *String_Builder, node: *Code_Node) {
    text := describe(node);

    append(builder, text);
}

// `value` is the tree of the local `name`, and has the type written as `type`.
expect :: (body: Typechecked(Code_Procedure_Body), name: string, tree: string, type: string) {
    declaration := local_named(body, name);
    got := describe(declaration.expression);
    got_type := type_text(declaration.type);

    assert(got == tree && got_type == type, "%: % of type %", name, got, got_type);
}

// The names and types of the declarations among the statements of a macro's expansion.
expansion :: (call: *Code_Node) -> string {
    block := (cast(*Code_Procedure_Call) call).macro_expansion_block;

    assert(block != null, "the call expands a macro");

    builder: String_Builder;

    for block.statements {
        if it_index append(*builder, "; ");

        if it.kind == .DECLARATION print_to_builder(*builder, "%", (cast(*Code_Declaration) it).name);
        else print_to_builder(*builder, "%", it.kind);
    }

    return builder_to_string(*builder);
}

check_forms :: () {
    program := build_and_collect("forms", SOURCE);

    assert(program.ok, "the program builds and its own checks hold");

    body := body_named(program, "calls");

    // An overloaded operator is the operator node that was written, with the operands in the written
    // order and the type of the procedure's result. `+`, `*`, `[`, `!=` and `+=`.
    expect(body, "sum", "(43 a a)", "Vec");
    expect(body, "scaled", "(42 3 a)", "Vec");
    expect(body, "second", "(500 a 1)", "s64");
    expect(body, "differs", "(132 a a)", "bool");

    assignment := body.expression.block.statements[5];

    assert(describe(assignment) == "(145 a sum)", "%", describe(assignment));

    // A macro call holds its expansion: one declaration per argument, then the body's statements.
    one := local_named(body, "one").expression;

    assert(expansion(one) == "x; result; RETURN", "%", expansion(one));
    assert(local_named(body, "one").type == type_info(s64));
    assert(local_named(body, "two").type == type_info(float32));

    two_block := (cast(*Code_Procedure_Call) local_named(body, "two").expression).macro_expansion_block;

    assert((cast(*Code_Declaration) two_block.statements[0]).type == type_info(float32), "the argument of the second expansion");

    // A `Code` argument is the `#code` directive, and the macro's `#insert` is a node of its own.
    wraps: [..] *Code_Procedure_Call;

    for body.expression.block.statements if it.kind == .PROCEDURE_CALL array_add(*wraps, cast(*Code_Procedure_Call) it);

    assert(wraps.count == 1 && expansion(wraps[0]) == "body; before; DIRECTIVE_INSERT", "%", expansion(wraps[0]));

    argument := wraps[0].arguments_sorted[0];

    assert(argument.kind == .DIRECTIVE_CODE && (cast(*Code_Directive_Code) argument).expression.kind == .BLOCK);

    // `using` on a parameter is listed on the header; on a statement it is a node of the block.
    for program.headers {
        header := it.expression;

        if header.name != "show" continue;

        assert(header.parameter_usings.count == 1 && describe(header.parameter_usings[0].expression) == "d");
    }

    usings := nodes_of_kind(body, .USING);

    assert(usings.count == 1 && describe((cast(*Code_Using) usings[0]).expression) == "derived");
    expect(body, "from_using", "id", "s64");
    expect(body, "tagged", "(46 derived tag)", "string");

    // A struct lists the members written in it, then the ones `using` brought.
    derived := struct_named(program, "Derived");
    members: String_Builder;

    for derived.block.members {
        member := cast(*Code_Declaration) it;

        print_to_builder(*members, "% %;", member.name, member.flags);
    }

    assert(builder_to_string(*members) == "base IS_MARKED_AS_AS;extra 0;id IS_IMPORTED;tag IS_IMPORTED;");

    // A procedure used as a value, and a procedure written where a value is expected.
    expect(body, "pointer", "inc", "procedure (s64) -> s64");
    expect(body, "through", "PROCEDURE_CALL", "s64");
    expect(body, "minus", "PROCEDURE_HEADER", "procedure (s64) -> s64");

    through := cast(*Code_Procedure_Call) local_named(body, "through").expression;

    assert(describe(through.procedure_expression) == "pointer");

    minus := cast(*Code_Procedure_Header) local_named(body, "minus").expression;

    assert(minus.body_or_null && minus.arguments.count == 1 && minus.arguments[0].name == "k");
}

#run check_forms();

main :: () {}
