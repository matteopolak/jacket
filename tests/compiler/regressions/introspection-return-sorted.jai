// `Code_Return.arguments_sorted` holds the returned values in the order of the results.
// Cites: [@cbouwense/xcom-clone, build.jai:17]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
named :: () -> a: int, b: int { return b = 3, a = 1; }
main :: () { named(); }
JAI

check :: () {
    program := build_and_collect("return sorted", SOURCE);
    returns := nodes_of_kind(body_named(program, "named"), .RETURN);

    assert(returns.count == 1);

    statement := cast(*Code_Return) returns[0];

    assert(statement.arguments_unsorted.count == 2);
    assert(statement.arguments_sorted.count == 2, "sorted values: %", statement.arguments_sorted.count);
    assert((cast(*Code_Literal) statement.arguments_sorted[0])._s64 == 1);
    assert((cast(*Code_Literal) statement.arguments_sorted[1])._s64 == 3);
}

#run check();

main :: () {}
