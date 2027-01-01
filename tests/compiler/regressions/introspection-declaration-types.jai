// Every declaration of type checked code records its type.
// Cites: [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 1:35:58]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
Record :: struct { count: int = 3; LIMIT :: 5; scale: float; }
calls :: () {
    for index: 0..1 {}
    minus := (k: int) -> int { return k - 1; };
}
main :: () { record: Record; calls(); }
JAI

check :: () {
    program := build_and_collect("declaration types", SOURCE);
    missing: [..] string;

    for struct_named(program, "Record").block.members {
        member := cast(*Code_Declaration) it;

        if !member.type array_add(*missing, member.name);
    }

    body := body_named(program, "calls");

    if !local_named(body, "index").type array_add(*missing, "index");

    minus := cast(*Code_Procedure_Header) local_named(body, "minus").expression;

    if !minus.arguments[0].type array_add(*missing, "k");

    assert(!missing.count, "declarations without a type: %", missing);
}

#run check();

main :: () {}
