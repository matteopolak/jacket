// Checks the rules of docs/spec/compile-time/compile-time-procedures.md.
#import "Basic";
#import "Compiler";

// Metaprogramming: turning code into nodes gives a flat sequence of expressions in which calls appear.
call_names :: (code: Code) -> [] string {
    names: [..] string;
    root, expressions := compiler_get_nodes(code);

    for expressions {
        if it.kind != .PROCEDURE_CALL continue;

        call := cast(*Code_Procedure_Call) it;
        if call.procedure_expression && call.procedure_expression.kind == .IDENT {
            array_add(*names, (cast(*Code_Ident) call.procedure_expression).name);
        }
    }

    return names;
}

first :: () {}
second :: () {}

CALLS :: #run call_names(#code {
    first();
    second();
    first();
});

// Generated functions are placed at application scope: the program can call one that a metaprogram adds.
#placeholder generated_at_compile_time;
#run add_build_string("generated_at_compile_time :: () -> int { return 31; }", -1);

// The same procedure can run at compile time and at run time.
where_am_i :: () -> bool {
    return #compile_time;
}

AT_COMPILE_TIME :: #run where_am_i();

// not yet: a procedure with a body marked `#compiler` is an error. The standard library marks some
// procedures that have bodies, so the check needs a way to tell those apart first.

main :: () {
    assert(CALLS.count == 3 && CALLS[0] == "first" && CALLS[1] == "second" && CALLS[2] == "first");
    assert(generated_at_compile_time() == 31);
    assert(AT_COMPILE_TIME && !where_am_i());
}
