// `procedure_bodies` does not list the body of a macro that no call asks for.
// Page: docs/spec/compile-time/messages.md, "Declaration messages".
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
unused :: (x: int) -> int #expand { return x; }
main :: () {}
JAI

check :: () {
    program := build_and_collect("macro bodies", SOURCE);

    for program.bodies assert(it.expression.header.name != "unused", "the macro's body is listed");
}

#run check();

main :: () {}
