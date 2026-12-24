// A call's `arguments_sorted` has one value per parameter, in the parameters' order: named arguments
// moved, omitted ones as their defaults, and the values for a variadic parameter as one
// `Code_Make_Varargs` node. `arguments_unsorted` keeps them as written.
// Ours: how public code finds a call's arguments.

#import "Basic";
#import "Compiler";

log_all :: (format: string, args: ..Any) {}

scale :: (x: int, by := 10, shift := 0) -> int {
    return x * by + shift;
}

sum :: (values: ..int) -> int {
    total := 0;
    for values total += it;
    return total;
}

call_of :: (code: Code) -> *Code_Procedure_Call {
    root := compiler_get_nodes(code);
    assert(root.kind == .PROCEDURE_CALL);
    return root.(*Code_Procedure_Call);
}

check :: () {
    call := call_of(#code log_all("% %", 1, "two"));

    assert(call.arguments_unsorted.count == 3);
    assert(call.arguments_sorted.count == 2);

    varargs := call.arguments_sorted[1].(*Code_Make_Varargs);

    assert(varargs.kind == .MAKE_VARARGS);
    assert(varargs.expressions.count == 2);
    assert(varargs.element_type.type == .ANY);

    numbers := call_of(#code sum(1, 2, 3));

    assert(numbers.arguments_sorted.count == 1);
    assert(numbers.arguments_sorted[0].(*Code_Make_Varargs).element_type.type == .INTEGER);

    none := call_of(#code sum());

    assert(none.arguments_sorted.count == 1);
    assert(none.arguments_sorted[0].(*Code_Make_Varargs).expressions.count == 0);

    spread := call_of(#code sum(.. .[1, 2]));

    assert(spread.arguments_sorted.count == 1);
    assert(spread.arguments_sorted[0].kind != .MAKE_VARARGS);

    defaulted := call_of(#code scale(1));

    assert(defaulted.arguments_unsorted.count == 1);
    assert(defaulted.arguments_sorted.count == 3);
    assert(defaulted.arguments_sorted[1].(*Code_Literal)._s64 == 10);

    named := call_of(#code scale(shift = 3, x = 2));

    assert(named.arguments_sorted.count == 3);
    assert(named.arguments_sorted[0].(*Code_Literal)._s64 == 2);
    assert(named.arguments_sorted[2].(*Code_Literal)._s64 == 3);
}

#run check();

main :: () {}
