// `Code_Block.owning_statement` is the node whose body the block is: the `if` of its branches, the
// `case` of an arm, a loop, a `push_context`. The block of a switch's arms belongs to the `if`.
// `Code_Block.parent` is the block around it.
// Ours: how public code walking a `Code` reads the two fields.

#import "Basic";
#import "Compiler";

check :: (code: Code) {
    root := compiler_get_nodes(code).(*Code_Block);
    statements := root.statements;

    conditional := statements[1].(*Code_If);

    assert(conditional.then_block.owning_statement == conditional);
    assert(conditional.else_block.owning_statement == conditional);
    assert(!root.parent && !root.owning_statement);
    assert(conditional.then_block.parent == root && conditional.else_block.parent == root);

    loop := statements[2].(*Code_While);

    assert(loop.block.owning_statement == loop);

    each := statements[3].(*Code_For);

    assert(each.block.owning_statement == each);

    switch_node := statements[4].(*Code_If);

    assert(switch_node.then_block.owning_statement == switch_node);

    for switch_node.then_block.statements {
        arm := it.(*Code_Case);
        assert(arm.then_block.owning_statement == arm);
        assert(arm.then_block.parent == switch_node.then_block);
    }

    pushed := statements[5].(*Code_Push_Context);

    assert(pushed.block.owning_statement == pushed);
    assert(switch_node.then_block.parent == root);

    nested := statements[6].(*Code_Block);

    assert(nested.parent == root && !nested.owning_statement);
}

#run check(#code {
    x := 1;
    if x {
        x += 1;
    } else x -= 1;

    while x > 0 x -= 1;

    for 0..3 {
        x += it;
    }

    if x == {
        case 0; x = 1;
        case 1; x = 3;
        case; x = 2;
    }

    push_context context {
        x += 1;
    }
    {
        x += 1;
    }
});

main :: () {}
