// The declarations in a macro's expansion have the types of that expansion.
// Cites: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:126]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
twice :: (x: $T) -> T #expand { result := x; return result + result; }
calls :: () {
    one := twice(4);
    two := twice(1.5);
}
main :: () { calls(); }
JAI

check :: () {
    program := build_and_collect("macro expansion types", SOURCE);
    body := body_named(program, "calls");

    for string.["one", "two"] {
        call := cast(*Code_Procedure_Call) local_named(body, it).expression;
        wanted := local_named(body, it).type;

        for call.macro_expansion_block.statements {
            if it.kind != .DECLARATION continue;

            declaration := cast(*Code_Declaration) it;

            assert(declaration.type == wanted, "`%` in the expansion has type %", declaration.name, type_text(declaration.type));
        }
    }
}

#run check();

main :: () {}
