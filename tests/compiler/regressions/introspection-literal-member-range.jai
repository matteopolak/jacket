// A struct literal's `name = value` starts at the name.
// Ours: docs/spec/extensions/metaprogram-extensions.md, "Node ranges and types".
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
S :: struct { a: int; }
main :: () { s := S.{a = 2}; }
JAI

check :: () {
    program := build_and_collect("literal member range", SOURCE);
    literal := cast(*Code_Literal) local_named(body_named(program, "main"), "s").expression;
    argument := cast(*Code_Binary_Operator) literal.struct_literal_info.arguments[0];

    assert(argument.c0 <= argument.left.c0, "starts at column %, the name at %", argument.c0, argument.left.c0);
    assert(argument.c1 >= argument.right.c1);
}

#run check();

main :: () {}
