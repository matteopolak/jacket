// An enum's members are among its block's `members`, and each covers its value.
// Ours: docs/spec/extensions/metaprogram-extensions.md, "Node ranges and types".
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
E :: enum u8 { A; B :: 5; } @n
main :: () { e := E.A; }
JAI

check :: () {
    program := build_and_collect("enum members", SOURCE);
    block := (cast(*Code_Enum) declaration_named(program, "E").expression).block;

    assert(block.members.count == 2, "members: %", block.members.count);

    second := block.members[1];

    assert(second.c1 - second.c0 == "B :: 5".count, "columns % to %", second.c0, second.c1);
}

// Notes after the `}` are outside the declaration.
check_declaration :: () {
    program := build_and_collect("enum declaration", SOURCE);
    declaration := declaration_named(program, "E");

    assert(declaration.c1 - declaration.c0 == "E :: enum u8 { A; B :: 5; }".count, "columns % to %", declaration.c0, declaration.c1);
}

#run check();
#run check_declaration();

main :: () {}
