// A call of a procedure in a struct's namespace resolves to that procedure.
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
Box :: struct { half :: (a: float32) -> float32 { return a / 2; } }
calls :: () {
    value := Box.half(3);
}
main :: () {
    calls();
}
JAI

check :: () {
    program := build_and_collect("namespaced call", SOURCE);
    call := cast(*Code_Procedure_Call) local_named(body_named(program, "calls"), "value").expression;

    assert(call.resolved_procedure_expression != null, "`Box.half(3)` resolves to a procedure");
}

#run check();

main :: () {}
