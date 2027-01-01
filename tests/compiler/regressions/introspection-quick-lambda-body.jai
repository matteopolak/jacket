// A quick lambda passed as an argument has a body in its tree.
// Cites: [@jblow-stream-2021-09-16-value, 1:50:13]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
apply :: (f: (int) -> int) -> int { return f(1); }
calls :: () { value := apply(x => x * 2); }
main :: () { calls(); }
JAI

check :: () {
    program := build_and_collect("quick lambda body", SOURCE);
    call := cast(*Code_Procedure_Call) local_named(body_named(program, "calls"), "value").expression;
    argument := call.arguments_sorted[0];

    assert(argument.kind == .PROCEDURE_HEADER);
    assert((cast(*Code_Procedure_Header) argument).body_or_null != null, "the lambda has no body");
}

#run check();

main :: () {}
