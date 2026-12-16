// `or_return` accepts only a procedure call: the macro inspects its argument as code and reports
// any other expression as a compile error.
#import "Basic";
#import "Compiler";

or_return :: (call: Code) -> int #expand {
    #run {
        root := compiler_get_nodes(call);

        if root.kind != .PROCEDURE_CALL {
            compiler_report("or_return expects a procedure call");
        }
    }

    value, ok := #insert call;

    if !ok return,invoker 0, false;

    return value;
}

run :: () -> int, bool {
    value := or_return(5);

    return value, true;
}

main :: () {
    run();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "or_return expects a procedure call"
