// A call's `resolved_procedure_expression` names the overload the program calls.
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
by :: (a: int) -> int { return a; }
by :: (a: string) -> int { return a.count; }
kind :: (x: int) -> string { return "int"; }
kind :: (x: string) -> string { return "string"; }
// The same call, once in each instance.
describe :: (x: $T) -> string { return kind(x); }
calls :: () {
    describe(1);
    describe("s");
    first := by(1);
    second := by("abc");
}
main :: () {
    calls();
}
JAI

check :: () {
    program := build_and_collect("resolved overload", SOURCE);
    body := body_named(program, "calls");
    wanted := string.["procedure (s64) -> s64", "procedure (string) -> s64"];

    for string.["first", "second"] {
        call := cast(*Code_Procedure_Call) local_named(body, it).expression;
        target := call.resolved_procedure_expression;

        assert(target && target.kind == .PROCEDURE_HEADER, "`%` names a procedure", it);

        got := type_text((cast(*Code_Procedure_Header) target).type);

        assert(got == wanted[it_index], "the call in `%` resolves to %, not %", it, wanted[it_index], got);
    }

    // The call in `describe` goes to a different `kind` in each instance.
    seen: [..] string;

    for program.bodies {
        if it.expression.header.name != "describe" continue;

        for node: nodes_of_kind(it, .PROCEDURE_CALL) {
            target := (cast(*Code_Procedure_Call) node).resolved_procedure_expression;

            array_add(*seen, type_text((cast(*Code_Procedure_Header) target).type));
        }
    }

    assert(seen.count == 2, "two instances of `describe`, each with its own body: %", seen);
    assert(seen[0] != seen[1], "each instance resolves its own `kind`: %", seen);
}

#run check();

main :: () {}
