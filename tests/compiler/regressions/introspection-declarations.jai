// What a metaprogram reads of declarations, statements, notes, constants and source positions.
// Cites: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:329]
#import "Basic";
#import "Compiler";
#import "String";

#load "support/introspection.jai";

// The line numbers below are counted in this string, from 1.
SOURCE :: #string JAI
COUNT :: 3 * 4;
NAME :: "jacket";
RATIO : float : 1.5;
Color :: enum u8 { RED; GREEN :: 5; BLUE; } @palette
Point :: struct @Serial @"two words" {
    x: int; @skip
    y: int = 2; @a @b
}
run :: () -> int, int { return 1, 2; } @entry
calls :: () {
    a, b := run();
    c, d: float;
    own := context;
    push_context own { local := 1; }
    #if COUNT > 2 { yes := 1; } else { no := 0; }
    for outer: 0..2 {
        for inner: 0..2 {
            if inner == 1 continue outer;
            if outer == 2 break outer;
        }
    }
    counter := 0;
    while spin := counter < 2 { counter += 1; if counter break spin; }
    total := 1 + 2.5;
    wide := cast(u16) 3;
    address := *total;
    loaded := address.*;
    text := "héllo";
    many := #string END
one
END;
    after := 2;
    defer after = 3;
    push_context,defer_pop own;
    last := 1;
}
main :: () { calls(); }
JAI

// The names of a compound declaration with what each is and its type.
names_of :: (node: *Code_Node) -> string {
    assert(node.kind == .COMPOUND_DECLARATION, "%", node.kind);

    compound := cast(*Code_Compound_Declaration) node;
    builder: String_Builder;

    for compound.comma_separated_assignment.arguments {
        declaration := cast(*Code_Declaration) it.node;

        print_to_builder(*builder, "% % %;", declaration.name, it.modifier, type_text(declaration.type));
    }

    return builder_to_string(*builder);
}

global :: (program: Program, name: string, type: string) -> *Code_Declaration {
    declaration := declaration_named(program, name);
    got := type_text(declaration.type);

    assert(got == type && (declaration.flags & .IS_CONSTANT) != 0, "%: % %", name, got, declaration.flags);

    return declaration;
}

check_declarations :: () {
    program := build_and_collect("declarations", SOURCE);

    assert(program.ok);

    // Constants, with their types and the values as written.
    count := global(program, "COUNT", "s64");

    assert(count.expression.kind == .BINARY_OPERATOR && count.expression.type == type_info(s64));

    name := cast(*Code_Literal) global(program, "NAME", "string").expression;

    assert(name.value_type == .STRING && name._string == "jacket");

    ratio := cast(*Code_Literal) global(program, "RATIO", "float32").expression;

    assert(ratio.value_type == .NUMBER && ratio._float64 == 1.5);

    // Notes, on every declaration that can carry one.
    enumeration := cast(*Code_Enum) global(program, "Color", "Type").expression;
    values: String_Builder;

    assert(notes_text(declaration_named(program, "Color").notes) == "palette");

    for enumeration.external_type.names print_to_builder(*values, "%=%;", it, enumeration.external_type.values[it_index]);

    assert(builder_to_string(*values) == "RED=0;GREEN=5;BLUE=6;");

    point := struct_named(program, "Point");
    members: String_Builder;

    assert(notes_text(point.notes) == "serial,two words", "%", notes_text(point.notes));

    for point.block.members {
        member := cast(*Code_Declaration) it;

        print_to_builder(*members, "% %;", member.name, notes_text(member.notes));
    }

    assert(builder_to_string(*members) == "x skip;y a,b;");
    assert(point.defined_type.members[0].notes.count == 1 && point.defined_type.members[1].notes[1] == "b");

    // Where things are.
    assert(point.l0 == 5 && point.l1 == 8);

    for program.headers {
        header := it.expression;

        if header.name == "run" assert(notes_text(header.notes) == "entry" && header.l0 == 9);
        if header.name == "calls" assert(header.l0 == 10 && header.l1 >= 10);
    }

    body := body_named(program, "calls");
    statements := body.expression.block.statements;

    // Compound declarations.
    assert(names_of(statements[0]) == "a DECLARE s64;b DECLARE s64;", "%", names_of(statements[0]));
    assert(names_of(statements[1]) == "c DECLARE float32;d DECLARE float32;", "%", names_of(statements[1]));

    // `push_context` and `#if`, which keeps both branches and says which was taken.
    push := cast(*Code_Push_Context) statements[3];

    assert(push.kind == .PUSH_CONTEXT && push.block && !push.push_context_flags);

    chosen := cast(*Code_If) statements[4];

    assert(chosen.kind == .IF && (chosen.if_flags & .IS_STATIC) != 0 && chosen.static_if_flags == .EVALUATED_AS_TRUE);
    assert(chosen.then_block && chosen.else_block && chosen.l0 == 15);

    // Loop control names its loop.
    controls: String_Builder;

    for nodes_of_kind(body, .LOOP_CONTROL) {
        control := cast(*Code_Loop_Control) it;

        print_to_builder(*controls, "% %;", control.control_type, control.target_ident.name);
    }

    assert(builder_to_string(*controls) == "CONTINUE outer;BREAK outer;BREAK spin;");

    // The types of expressions.
    wanted := string.["total float32", "wide u16", "address *float32", "loaded float32", "text string", "many string"];

    for wanted {
        space := 0;

        while it[space] != #char " " space += 1;

        local := local_named(body, slice(it, 0, space));
        got := type_text(local.expression.type);

        assert(got == slice(it, space + 1, it.count - space - 1), "% has type %", it, got);
    }

    assert(local_named(body, "total").expression.kind == .BINARY_OPERATOR);
    assert(local_named(body, "wide").expression.kind == .CAST);

    // Lines after a here-string.
    assert(local_named(body, "text").l0 == 28);
    assert(local_named(body, "many").l0 == 29);
    assert(local_named(body, "after").l0 == 32);

    // `push_context,defer_pop` lasts to the end of the scope: the rest is its block.
    pushes := nodes_of_kind(body, .PUSH_CONTEXT);

    assert(pushes.count == 2);

    deferred := cast(*Code_Push_Context) pushes[1];

    assert(deferred.push_context_flags == .DEFER_POP);
    assert(deferred.block.statements.count == 1 && (cast(*Code_Declaration) deferred.block.statements[0]).name == "last");
    assert(nodes_of_kind(body, .DEFER).count == 1);
}

#run check_declarations();

main :: () {}
