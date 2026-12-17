// A `for` with no names written still has its `it` and `it_index` idents in its nodes, so a
// metaprogram can read them, and the loop goes back through compiler_get_code unchanged.
#import "Basic";
#import "Compiler";

counting :: #code for 10..12 total += it * it_index;

rebuilt :: () -> Code #compile_time {
    root := compiler_get_nodes(counting);

    assert(root.kind == .FOR, "got %", root.kind);
    loop := cast(*Code_For) root;

    assert(loop.ident_it != null && loop.ident_it.name == "it");
    assert(loop.ident_it_index != null && loop.ident_it_index.name == "it_index");

    return compiler_get_code(root);
}

main :: () {
    total := 0;
    #insert #run rebuilt();

    assert(total == 35, "got %", total);
    print("ok\n");
}
// Cites: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:174], [@jblow-stream-2019-09-04-compiler-pro-gramming, 2:40:06]
