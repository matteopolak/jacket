// Conformance for docs/spec/macros/syntax-trees.md. The checks run at compile time, in `#run` blocks.
#import "Basic";
#import "Compiler";

TARGET :: #string JAI
#import "Basic";
hits := 0;
original_target :: (value: s64) -> s64 {
    return value + 1;
}
main :: () {}
JAI

// The sum of the integer literals in a piece of code, read from a fresh set of nodes.
literal_sum :: (code: Code) -> s64 {
    root, nodes := compiler_get_nodes(code);
    total: s64;

    for nodes {
        if it.kind != .LITERAL continue;
        literal := cast(*Code_Literal) it;
        if literal.value_type == .NUMBER total += literal._s64;
    }

    return total;
}

// Doubles every integer literal in the nodes of its own copy, and returns the result as code.
doubled :: (code: Code) -> Code {
    root, nodes := compiler_get_nodes(code);

    for nodes {
        if it.kind != .LITERAL continue;
        literal := cast(*Code_Literal) it;
        if literal.value_type == .NUMBER literal._s64 *= 2;
    }

    return compiler_get_code(root);
}

apply :: (code: Code) #expand {
    changed :: #run doubled(code);
    #insert changed;
}

SAMPLE :: #code 1 + 2 * 3;

check_getting_nodes :: () {
    // Getting syntax trees: the call yields the root and the expressions, flattened.
    root, nodes := compiler_get_nodes(SAMPLE);

    assert(root != null && root.kind == .BINARY_OPERATOR, "the root of `1 + 2 * 3` is a binary operator");
    assert(nodes.count == 5, "the expressions come back as a flat array");
    found_root := false;
    literals := 0;

    for nodes {
        if it == root found_root = true;
        if it.kind == .LITERAL literals += 1;
    }

    assert(found_root && literals == 3, "the flat array holds the root and every literal");

    // Syntax tree nodes: every node keeps a pointer to its load, and its source position.
    all_loaded := true;
    for nodes if it.enclosing_load == null || it.l0 < 1 all_loaded = false;

    assert(all_loaded && root.enclosing_load == nodes[0].enclosing_load, "each node records the file it was loaded from");

    // Each call returns a copy that may be modified destructively.
    _, first := compiler_get_nodes(SAMPLE);
    for first {
        if it.kind != .LITERAL continue;
        literal := cast(*Code_Literal) it;
        literal._s64 = 100;
    }

    assert(literal_sum(SAMPLE) == 6, "a later call sees the original code, not the edited copy");
}

check_modifying :: () {
    // Modifying syntax trees: the edited tree goes back to the compiler as code, resolved where the original was written.
    assert(#run literal_sum(#code 4 + 5) == 9, "reading the literals");
    changed :: #run doubled(#code 4 + 5);
    assert(literal_sum(changed) == 18, "the edited tree gives edited code");
}

total_after_apply :: () -> s64 {
    total: s64 = 1;

    step :: #code {
        total += 5;
    };

    apply(step);
    apply(step);

    return total;
}

check_workspace_edit :: () {
    // A procedure's tree is read and modified after type checking, and the procedure is compiled again.
    w := compiler_create_workspace("tree edit");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(TARGET, w);

    edited := false;
    statements_before := 0;
    statements_after := 0;

    while true {
        message := compiler_wait_for_message();

        if message.kind == .TYPECHECKED {
            for tc: (cast(*Message_Typechecked) message).procedure_bodies {
                if !tc.expression.header || tc.expression.header.name != "original_target" || edited continue;

                // The tree of a type-checked procedure carries the result type of each expression.
                ret := cast(*Code_Return) tc.expression.block.statements[0];
                sum := ret.arguments_unsorted[0].expression;

                assert(sum.kind == .BINARY_OPERATOR && sum.type == type_info(s64), "a node records its own result type");

                prefix := compiler_get_nodes(#code {
                    hits += 1;
                });

                assert(prefix.kind == .BLOCK, "a block of statements");
                block := cast(*Code_Block) prefix;
                statements: [..] *Code_Node;

                statements_before = tc.expression.block.statements.count;

                for node: block.statements array_add(*statements, node);
                for node: tc.expression.block.statements array_add(*statements, node);

                tc.expression.block.statements = .{ statements.count, statements.data };
                statements_after = tc.expression.block.statements.count;
                compiler_modify_procedure(w, tc.expression);
                edited = true;
            }
        }

        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .NONE, "the edited program compiles");
            break;
        }
    }

    compiler_end_intercept(w);
    assert(edited && statements_after == statements_before + 1, "the procedure's tree was edited and compiled again");
}

#run check_getting_nodes();
#run check_modifying();
#run check_workspace_edit();

main :: () {
    assert(total_after_apply() == 21, "edited code inserted into the program");
    print("ok\n");
}

// test.interpreter_only: true
