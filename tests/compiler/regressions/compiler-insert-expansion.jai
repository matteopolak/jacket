// An `#insert` reports the code it stands for in `expansion`, and `is_internal` for the
// `internal` flag. A parenthesized expression has `IS_PARENTHESIZED`, a declaration is a
// `Code_Scope_Entry`, and a call's `arguments_unsorted` are `Code_Argument` values.
#import "Basic";
#import "Compiler";

twice :: (value: int, $body: Code) #expand {
    total := value;
    #insert body;
    total += value;
}

#run {
    root := compiler_get_nodes(#code {
        twice(2, #code total += 1);
        grouped := (1 + 2);
        ungrouped := 1 + 2;
    });
    block := cast(*Code_Block) root;
    call := cast(*Code_Procedure_Call) block.statements[0];
    expansion := call.macro_expansion_block;
    insert: *Code_Directive_Insert;

    for expansion.statements {
        if it.kind == .DIRECTIVE_INSERT insert = cast(*Code_Directive_Insert) it;
    }

    assert(insert != null);
    assert(!insert.is_internal);
    assert(insert.expansion != null);
    assert(insert.expansion.kind == .BINARY_OPERATOR);

    arguments: [] Code_Argument = call.arguments_unsorted;

    assert(arguments.count == 2);
    assert(arguments[0].expression.kind == .LITERAL);

    grouped := cast(*Code_Declaration) block.statements[1];
    ungrouped := cast(*Code_Declaration) block.statements[2];

    assert(grouped.expression.node_flags & .IS_PARENTHESIZED != 0);
    assert(ungrouped.expression.node_flags & .IS_PARENTHESIZED == 0);

    entry: *Code_Scope_Entry = grouped;

    assert(entry.name == "grouped");
    assert(block.members.count == 2);
    assert(block.members[1].name == "ungrouped");
}

#run {
    root := compiler_get_nodes(#code {
        #insert,internal #code 1;
    });
    insert := cast(*Code_Directive_Insert) (cast(*Code_Block) root).statements[0];

    assert(insert.is_internal);
}

main :: () {}
// Cites: [@acoto87/jai-modules, meta/module.jai:122], [@cbouwense/terraria-clone, build.jai:21]
