// Where a metaprogram is told each node is, and how it is told about parentheses.
// Cites: [@kevinw/peel-c94c182cff8, src/ui/persist_controls.jai:166]
// Cites: [@ostef/ohmygui-fc4bed604cb, generate_docs.jai:208]
// Cites: [@ostef/vk-engine-416c41e440c, Modules/Build_Utils/generate_api.jai:151]
#import "Basic";
#import "Compiler";
#import "String";

#load "support/introspection.jai";

SOURCE :: #string JAI
main :: () {
    s := "é"; x := 1;
    y := (x + 2) * 3;
}
JAI

// The text of `node`, cut out of SOURCE by its lines and columns: both count from 1, columns count
// bytes, and the end column is one past the last byte.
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

    assert(x.l0 == 2 && x.c0 == 16, "`x` starts at %:%", x.l0, x.c0);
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
}

#run check();

main :: () {}
