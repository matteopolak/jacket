// A call of a `#expand` macro carries `macro_expansion_block`: one declaration per argument,
// then the statements of the macro's body. A procedure type is flagged `TYPE_ONLY`.
#import "Basic";
#import "Compiler";

twice :: (value: int, $body: Code) #expand {
    total := value;
    #insert body;
    total += value;
}

plain :: (a: int) -> int {
    return a;
}

callback: (int) -> int;

#run {
    root := compiler_get_nodes(#code {
        twice(2, #code total += 1);
        plain(3);
    });
    block := cast(*Code_Block) root;
    macro_call := cast(*Code_Procedure_Call) block.statements[0];
    plain_call := cast(*Code_Procedure_Call) block.statements[1];

    assert(plain_call.macro_expansion_block == null);
    expansion := macro_call.macro_expansion_block;

    assert(expansion != null);
    assert(expansion.statements.count == 5);
    assert(expansion.statements[0].kind == .DECLARATION);
    assert((cast(*Code_Declaration) expansion.statements[0]).name == "value");
    assert((cast(*Code_Declaration) expansion.statements[1]).name == "body");
}

#run {
    root := compiler_get_nodes(#code {
        callback: (int) -> int;
    });
    declaration := cast(*Code_Declaration) (cast(*Code_Block) root).statements[0];
    header := cast(*Code_Procedure_Header) declaration.type_inst.type_valued_expression;

    assert(header.kind == .PROCEDURE_HEADER);
    assert(header.procedure_flags & .TYPE_ONLY != 0);
}

#run {
    root := compiler_get_nodes(#code plain);
    ident := cast(*Code_Ident) root;
    header := cast(*Code_Procedure_Header) ident.resolved_declaration.expression;

    assert(header.procedure_flags & .TYPE_ONLY == 0);
}

countdown :: ($n: int) #expand {
    #if n > 0 countdown(n - 1);
}

// A macro that calls itself is written once: the call inside it has no block.
#run {
    root := compiler_get_nodes(#code countdown(3));
    block := (cast(*Code_Procedure_Call) root).macro_expansion_block;

    assert(block != null);
    assert(block.statements.count == 2);
    condition := cast(*Code_If) block.statements[1];

    assert(condition.kind == .IF);
    inner := cast(*Code_Procedure_Call) condition.then_block.statements[0];

    assert(inner.kind == .PROCEDURE_CALL);
    assert(inner.macro_expansion_block == null);
}

main :: () {}
// Cites: [@dbechrd/jai-assertive, module.jai:115], [@absolute-bajoding-2026-11-19-computers-dont-need-line-numbers-humans, 0:04:53]
