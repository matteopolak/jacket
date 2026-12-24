// A parameter's `Code_Declaration` says how it was written (`$x`, `$$x`, `#discard`), and
// Program_Print prints it that way.
// Ours: how a metaprogram reads and reprints a procedure header.

#import "Basic";
#import "Compiler";
#import "Program_Print";
#import "String";

check :: () {
    header := compiler_get_nodes(#code (a: int, $n: int, $$m: int, #discard y: int) {}).(*Code_Procedure_Header);

    assert(header.arguments.count == 4);
    assert(header.arguments[0].flags == 0);
    assert((header.arguments[1].flags & .IS_CONSTANT) != 0);
    assert((header.arguments[2].flags & .AUTO_VALUE_BAKE) != 0);
    assert((header.arguments[3].flags & .IS_MARKED_AS_DISCARD) != 0);

    builder: String_Builder;

    print_expression(*builder, header);
    text := builder_to_string(*builder);

    print("%\n", text);
    assert(contains(text, "$n: int"), "%", text);
    assert(contains(text, "$$m: int"), "%", text);
    assert(contains(text, "#discard y: int"), "%", text);
}

#run check();

main :: () {}
