// A branch of an `ifx` is a block, and its parent is the block the `ifx` is in.
// Ours: every block of a syntax tree has its parent.
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
main :: () {
    b := true;
    x := ifx b then 1 else 2;
}
JAI

check :: () {
    program := build_and_collect("ifx parent", SOURCE);
    body := body_named(program, "main");
    branch := cast(*Code_If) local_named(body, "x").expression;

    assert(branch.then_block.parent == body.expression.block);
    assert(branch.else_block.parent == body.expression.block);
}

#run check();

main :: () {}
