// What a metaprogram reads from a typechecked program: a quick lambda's header has QUICK, an ordinary one does
// not, a loop names the declarations of `it` and `it_index` (flagged IS_ITERATOR), and the members a struct
// brings in with `using` are listed as IS_IMPORTED beside the ones written in its body.
#import "Basic";
#import "Compiler";

SOURCE :: #string END
Base :: struct { a: int; b: int; }
Derived :: struct { using base: Base; c: int; }

plain :: (x: int) -> int { return x; }

main :: () {
    quick := (x: int) => x + 1;
    total := 0;
    for value, position: 0..3 total += value + position + quick(1) + plain(1);
}
END

#run {
    workspace := compiler_create_workspace("Code node compatibility probe");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    compiler_begin_intercept(workspace);
    add_build_string(SOURCE, workspace);

    quick_headers := 0;
    plain_header := false;
    loops := 0;
    imported := 0;
    own := 0;

    while true {
        message := compiler_wait_for_message();
        if !message break;

        if message.workspace == workspace && message.kind == .TYPECHECKED {
            typechecked := cast(*Message_Typechecked) message;

            for item: typechecked.procedure_headers {
                header := item.expression;
                if header.procedure_flags & .QUICK quick_headers += 1;

                if header.name == "plain" {
                    plain_header = true;
                    assert((header.procedure_flags & .QUICK) == 0);
                    assert((header.procedure_flags & .COMPILER_GENERATED) == 0);
                }
            }

            for body: typechecked.procedure_bodies {
                for node: body.subexpressions {
                    if node.kind != .FOR continue;

                    loop := cast(*Code_For) node;
                    if loop.ident_it == null || loop.ident_it.name != "value" || loop.ident_it_index == null || loop.ident_it_index.name != "position" continue;

                    loops += 1;
                    assert(loop.ident_decl != null);
                    assert(loop.ident_decl.name == "value");
                    assert((loop.ident_decl.flags & .IS_ITERATOR) != 0);
                    assert(loop.index_decl != null);
                    assert(loop.index_decl.name == "position");
                    assert((loop.index_decl.flags & .IS_ITERATOR) != 0);
                }
            }

            for item: typechecked.structs {
                definition := item.expression;
                if definition.defined_type.name != "Derived" continue;

                for member: definition.block.members {
                    declaration := cast(*Code_Declaration) member;
                    if declaration.flags & .IS_IMPORTED imported += 1;
                    else own += 1;
                }
            }
        }

        if message.workspace == workspace && message.kind == .COMPLETE break;
    }

    compiler_end_intercept(workspace);
    assert(quick_headers >= 1);
    assert(plain_header);
    assert(loops == 1);
    assert(imported == 2);
    assert(own == 2);
}

main :: () {}
// Cites: [@jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree, 0:07:22], [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 1:35:58]
