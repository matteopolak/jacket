// The type of a struct declared inside a struct has its name in the messages.
// Cites: [@evocn/graphics, modules/ctags/module.jai:208]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
Outer :: struct { Inner :: struct { a: int; } }
main :: () { value: Outer.Inner; }
JAI

check :: () {
    program := build_and_collect("nested struct", SOURCE);

    assert(struct_named(program, "Inner") != null);
}

#run check();

main :: () {}
