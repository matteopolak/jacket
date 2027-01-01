// A `while` that names its value keeps the name in its tree.
// Cites: [@jblow-2015-04-09-rewriting-dependency-system, 0:39:55]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
calls :: () {
    limit := 3;
    while remaining := limit { limit -= 1; }
}
main :: () { calls(); }
JAI

check :: () {
    program := build_and_collect("while name", SOURCE);
    body := body_named(program, "calls");

    assert(local_named(body, "remaining") != null);
}

#run check();

main :: () {}
