// The scope directives are code nodes: `#scope_bind`, the `#scope_*` values and the visibility directives.
#import "Basic";
C :: #import "Compiler";

#run {
    code := #code {
        #scope_bind(target)(first, second);
        value := #scope_ident(first);
        parent := #scope_parent(target);
        made := #scope_make(target);
        here := #scope_current;

        #scope_file;
    };

    root := C.compiler_get_nodes(code);
    block := cast(*C.Code_Block) root;

    assert(block.statements.count == 6);

    bind := block.statements[0];

    assert(bind.kind == .DIRECTIVE_BIND_SCOPE);
    bound := cast(*C.Code_Directive_Bind_Scope) bind;

    assert(bound.scope_argument.kind == .IDENT);
    assert((cast(*C.Code_Ident) bound.scope_argument).name == "target");
    assert(bound.idents.count == 2);
    assert(bound.idents[0].name == "first" && bound.idents[1].name == "second");

    kinds: [4] C.Code_Directive_Get_Scope.Get_Scope_Type;
    expected := C.Code_Directive_Get_Scope.Get_Scope_Type.[.IDENT, .PARENT, .MAKE, .CURRENT];

    for 1..4 {
        declaration := cast(*C.Code_Declaration) block.statements[it];

        assert(declaration.expression.kind == .DIRECTIVE_GET_SCOPE);
        get := cast(*C.Code_Directive_Get_Scope) declaration.expression;

        assert(get.get_scope_type == expected[it - 1]);

        if it < 4 {
            assert(get.argument != null);
        } else {
            assert(get.argument == null);
        }
    }

    first := cast(*C.Code_Directive_Get_Scope) (cast(*C.Code_Declaration) block.statements[1]).expression;

    assert((cast(*C.Code_Ident) first.argument).name == "first");

    visibility := block.statements[5];

    assert(visibility.kind == .DIRECTIVE_SET_SCOPE);
    assert((cast(*C.Code_Directive_Set_Scope) visibility).scope_type == .FILE);
    assert(visibility.kind == .DIRECTIVE_SCOPE);
    assert((cast(*C.Code_Directive_Scope) visibility).scope_type == .FILE);

    // A copy keeps the shapes.
    again := C.compiler_get_nodes(C.compiler_get_code(root, code));
    copy := cast(*C.Code_Block) again;

    assert(copy.statements[0].kind == .DIRECTIVE_BIND_SCOPE);
    assert((cast(*C.Code_Directive_Bind_Scope) copy.statements[0]).idents.count == 2);
}

main :: () {
    print("ok\n");
}

// Cites: [@gufnz/jaimodules-jai_parser, parser.jai:330], [@evocn/graphics, modules/ctags/module.jai:65], [@stuart-mouse/jai-code-format, module.jai:834]
//= stdout
//| ok
//= stderr
