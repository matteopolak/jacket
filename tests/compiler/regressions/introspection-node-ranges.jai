// Where a metaprogram is told each node is, and how it is told about parentheses.
// Cites: [@kevinw/peel-c94c182cff8, src/ui/persist_controls.jai:166]
// Cites: [@ostef/ohmygui-fc4bed604cb, generate_docs.jai:208]
// Cites: [@ostef/vk-engine-416c41e440c, Modules/Build_Utils/generate_api.jai:151]
#import "Basic";
#import "Compiler";
#import "String";

#load "support/introspection.jai";

SOURCE :: #string JAI
E :: enum u8 { A; B :: 5; } @e
twice :: ($$n: int) -> int { return n * 2; }
count :: (values: ..int) -> int { return values.count; }
main :: () {
    s := "é"; x := 1;
    y := (x + 2) * 3;
    v: Pair;
    using v;
    y += 1;
    #insert "y = 3;";
    if y y = 5;
    while y > 100 y -= 1;
    for 0..1 y += it;
    defer y = 0;
    y = twice(y);
    y = count(1, 2);
    if !y return;
    #if true { y = 6; }
    #if true y = 7; else { y = 8; }
}
Pair :: struct {
    a: int;
}
JAI

// The text of `node`, cut out of SOURCE by its lines and columns: both count from 1, columns count
// bytes, and the end column is one past the last byte.
check_statements :: (body: Typechecked(Code_Procedure_Body)) {
    wanted := string.[
        "using v", "y += 1", "#insert \"y = 3;\"", "if y y = 5", "while y > 100 y -= 1", "for 0..1 y += it",
        "defer y = 0", "if !y return",
    ];

    for wanted {
        found := false;

        for statement: body.subexpressions {
            if written(statement) == it found = true;
        }

        assert(found, "no statement is written `%`", it);
    }
}

written :: (node: *Code_Node) -> string {
    offset :: (line: int, column: int) -> int {
        at := 0;

        for 1..line - 1 {
            while SOURCE[at] != #char "\n" at += 1;
            at += 1;
        }

        return at + column - 1;
    }

    from := offset(node.l0, node.c0);

    return slice(SOURCE, from, offset(node.l1, node.c1) - from);
}

check :: () {
    program := build_and_collect("node ranges", SOURCE);
    body := body_named(program, "main");

    // `é` is two bytes: the declaration after it starts at column 16.
    x := local_named(body, "x");

    assert(x.l0 == 5 && x.c0 == 16, "`x` starts at %:%", x.l0, x.c0);
    assert(written(x) == "x := 1", "`x` is `%`", written(x));

    flagged := 0;

    for nodes_of_kind(body, .BINARY_OPERATOR) {
        if !(it.node_flags & .IS_PARENTHESIZED) continue;

        // The flag is on the node inside the parentheses.
        assert((cast(*Code_Binary_Operator) it).operator_type == #char "+", "`%` is flagged", written(it));
        flagged += 1;
    }

    assert(flagged == 1, "% parenthesized operators", flagged);

    // An operand leaves out its own parentheses; the expression around it covers them.
    operators := string.["x + 2", "(x + 2) * 3"];
    found := 0;

    for nodes_of_kind(body, .BINARY_OPERATOR) for wanted: operators {
        if written(it) == wanted found += 1;
    }

    assert(found == 2, "% of the two operators are written as expected", found);

    // A statement leaves out its `;`.
    check_statements(body);

    // A procedure with a `$$` parameter is polymorphic.
    for program.declarations {
        declaration := it.expression;

        if declaration.name != "twice" continue;

        header := cast(*Code_Procedure_Header) declaration.expression;

        assert(!!(header.procedure_flags & .POLYMORPHIC), "`twice` is not polymorphic");
    }

    // The type node of `values: ..int` includes the `..`.
    for program.declarations {
        declaration := it.expression;

        if declaration.name != "count" continue;

        header := cast(*Code_Procedure_Header) declaration.expression;
        type_inst := header.arguments[0].type_inst;

        assert(written(type_inst) == "..int", "the parameter's type node is `%`", written(type_inst));
    }

    // The block of an `#if` branch runs over its braces; without them, over its statement.
    blocks := string.["{ y = 6; }", "y = 7", "{ y = 8; }"];

    for wanted: blocks {
        found := false;

        for nodes_of_kind(body, .IF) {
            branches := cast(*Code_If) it;

            if written(branches.then_block) == wanted found = true;
            if branches.else_block && written(branches.else_block) == wanted found = true;
        }

        assert(found, "no block is written `%`", wanted);
    }

    // An enum runs from the word `enum` to after its `}`, as a struct does from `struct`.
    enumeration := declaration_named(program, "E").expression;

    assert(written(enumeration) == "enum u8 { A; B :: 5; }", "the enum is `%`", written(enumeration));
}

#run check();

main :: () {}
