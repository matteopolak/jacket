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
}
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
}

#run check();

main :: () {}
