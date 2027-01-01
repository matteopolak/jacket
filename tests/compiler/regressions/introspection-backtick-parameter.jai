// A name with a backtick in a macro's body refers to the caller's parameter or named return,
// not to the macro's own variable of the same name.
// Ours: a name with a backtick reaches the caller.
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
peek :: () #expand {
    value := 2.0;
    result := "own";
    first := `value;
    second := `result;
}
outer :: (value: int) -> result: bool {
    peek();
    return;
}
main :: () { outer(1); }
JAI

check :: () {
    program := build_and_collect("backtick parameter", SOURCE);
    body := body_named(program, "outer");
    call: *Code_Procedure_Call;

    for body.block.statements if it.kind == .PROCEDURE_CALL call = cast(*Code_Procedure_Call) it;

    wanted := (*Type_Info).[type_info(int), type_info(bool)];
    seen := 0;

    for call.macro_expansion_block.statements {
        if it.kind != .DECLARATION continue;

        declaration := cast(*Code_Declaration) it;
        if declaration.name != "first" && declaration.name != "second" continue;

        name := cast(*Code_Ident) declaration.expression;
        target := name.resolved_declaration;

        assert(target != null, "`%` names no declaration", name.name);
        assert(target.type == wanted[seen], "`%` refers to a declaration of type %", name.name, type_text(target.type));
        seen += 1;
    }

    assert(seen == 2, "% names", seen);
}

#run check();

main :: () {}
