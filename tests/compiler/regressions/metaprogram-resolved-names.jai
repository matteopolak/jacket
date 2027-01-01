// A metaprogram is told what checking found for names: the types of each polymorphic instance's
// own locals, the declaration a member name refers to, the type of an array's `count` and the
// declaration of `it`.
// Ours: issue 127 and what the typed tree answers for names.
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
Base :: struct { id: int; LIMIT :: 5; }
Color :: enum { RED; }
held :: (x: $T) { y := x; z := y; }
members :: () {
    base: Base;
    a := base.id;
    b := base.LIMIT;
    c := Color.RED;
    items: [] int;
    n := items.count;
    for items { d := it; }
    local :: (amount: int) {}
    local(1);
    later();
}
later :: () {
}
// Never expanded, and written after everything else.
unused :: (code: Code) #expand { #insert code; }
main :: () { held(true); held("s"); members(); }
JAI

check :: () {
    program := build_and_collect("resolved names", SOURCE);
    instances := 0;

    for program.bodies if it.expression.header.name == "held" {
        argument := it.expression.header.arguments[0].type;

        for name: string.["y", "z"] assert(local_named(it, name).type == argument, "`%` of the instance with %", name, type_text(argument));

        instances += 1;
    }

    assert(instances == 2, "% instances", instances);

    body := body_named(program, "members");
    wanted := string.["id", "LIMIT", "RED", "it"];
    found: [4] bool;

    for body.subexpressions {
        if it.kind != .IDENT continue;

        name := cast(*Code_Ident) it;

        if name.name == "count" assert(name.type == type_info(int), "`count` is %", type_text(name.type));

        for wanted, index: wanted if name.name == wanted {
            declaration := name.resolved_declaration;

            assert(declaration && declaration.name == wanted, "`%` names no declaration", wanted);
            found[index] = true;
        }
    }

    for found assert(it, "no use of `%`", wanted[it_index]);

    local := local_named(body, "local");

    assert(local.type != null, "the local procedure has no type");

    header := cast(*Code_Procedure_Header) local.expression;

    assert(header.name == "local" && header.arguments[0].type == type_info(int), "header `%`", header.name);

    laters := 0;

    for body.subexpressions {
        if it.kind != .IDENT continue;

        name := cast(*Code_Ident) it;

        if name.name == "later" {
            // The declaration covers its value, not only its name.
            declaration := name.resolved_declaration;

            assert(declaration.l1 == declaration.expression.l1, "`later` ends on line %, its value on %", declaration.l1, declaration.expression.l1);
        }

        if name.name == "id" assert(cast(bool) (name.flags & .IS_RHS_OF_DOT_DEREFERENCE));
        if name.name == "later" laters += 1;
    }

    assert(laters > 0, "no use of `later`");

    unused := 0;

    for program.declarations if it.expression.name == "unused" {
        macro_header := cast(*Code_Procedure_Header) it.expression.expression;

        if !macro_header.body_or_null continue;

        inserted := cast(*Code_Directive_Insert) macro_header.body_or_null.block.statements[0];
        code := cast(*Code_Ident) inserted.expression;

        assert(code.resolved_declaration != null, "`code` names no parameter");
        unused += 1;
    }

    assert(unused == 1, "the macro's body was not reported");
}

#run check();

main :: () {}
