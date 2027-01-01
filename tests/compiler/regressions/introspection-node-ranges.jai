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
scale :: (by := 13.5, least: float64 = -1.5) {}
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
    half := 9.5;
    scale();
    c := context;
    push_context c { y = 10; }
    three: [3] int;
    y = count(..three);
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
// Every block a statement holds names it; a struct's block names its struct instead.
check_owners :: (program: Program, body: Typechecked(Code_Procedure_Body)) {
    owned :: (block: *Code_Block, by: *Code_Node) {
        assert(block.owning_statement == by, "a block of a % does not name it", by.kind);
    }

    checked: [..] Code_Node.Kind;

    for body.subexpressions {
        if it.kind == {
            case .IF;
                owned((cast(*Code_If) it).then_block, it);
            case .WHILE;
                owned((cast(*Code_While) it).block, it);
            case .FOR;
                owned((cast(*Code_For) it).block, it);
            case .DEFER;
                owned((cast(*Code_Defer) it).block, it);
            case .PUSH_CONTEXT;
                owned((cast(*Code_Push_Context) it).block, it);
            case;
                continue;
        }

        array_add_if_unique(*checked, it.kind);
    }

    assert(checked.count == 5, "% kinds of statement with a block were seen", checked.count);
    assert(program.structs.count > 0, "no struct was reported");

    for program.structs {
        block := it.expression.block;

        assert(block.belongs_to_struct == it.expression, "a struct's block does not name it");
        assert(!block.owning_statement, "a struct's block has an owning statement");
    }
}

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

    assert(x.l0 == 6 && x.c0 == 16, "`x` starts at %:%", x.l0, x.c0);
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

    check_owners(program, body);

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

    // A literal has the type it ends up with where it is used.
    numbers := string.["9.5", "13.5", "1.5"];
    types := string.["float32", "float32", "float64"];
    seen: [3] int;

    for program.declarations {
        declaration := it.expression;

        if declaration.name != "scale" continue;

        header := cast(*Code_Procedure_Header) declaration.expression;

        assert(type_text(header.arguments[0].expression.type) == "float32", "`by` defaults to a %", type_text(header.arguments[0].expression.type));
    }

    for body.subexpressions {
        if it.kind != .LITERAL continue;

        for number, at: numbers {
            if written(it) != number continue;

            assert(type_text(it.type) == types[at], "`%` is a %", number, type_text(it.type));
            seen[at] += 1;
        }
    }

    assert(seen[0] == 1, "`9.5` was seen % times", seen[0]);

    // An omitted argument is the default, with the same type.
    for nodes_of_kind(body, .PROCEDURE_CALL) {
        call := cast(*Code_Procedure_Call) it;

        if written(call) != "scale()" continue;

        assert(type_text(call.arguments_sorted[0].type) == "float32", "`by` is passed as a %", type_text(call.arguments_sorted[0].type));
    }

    // A spread argument reports what is written after the `..`; the sorted argument reports the
    // slice the parameter receives.
    for nodes_of_kind(body, .PROCEDURE_CALL) {
        call := cast(*Code_Procedure_Call) it;

        if written(call) != "count(..three)" continue;

        own := type_text(call.arguments_unsorted[0].expression.type);
        passed := type_text(call.arguments_sorted[0].type);

        assert(own == "[3] s64", "`three` is spread as a %", own);
        assert(passed == "[] s64", "`values` receives a %", passed);

        // They are two nodes, each with its own number.
        copy := call.arguments_sorted[0].serial;
        original := call.arguments_unsorted[0].expression.serial;

        assert(copy != original, "both nodes are numbered %", copy);
    }

    // The block of an `#if` branch runs over its braces; without them, over its statement.
    blocks := string.["{ y = 6; }", "y = 7", "{ y = 8; }"];

    for wanted: blocks {
        block_found := false;

        for nodes_of_kind(body, .IF) {
            branches := cast(*Code_If) it;

            if written(branches.then_block) == wanted block_found = true;
            if branches.else_block && written(branches.else_block) == wanted block_found = true;
        }

        assert(block_found, "no block is written `%`", wanted);
    }

    // An enum runs from the word `enum` to after its `}`, as a struct does from `struct`.
    enumeration := declaration_named(program, "E").expression;

    assert(written(enumeration) == "enum u8 { A; B :: 5; }", "the enum is `%`", written(enumeration));
}

#run check();

main :: () {}
