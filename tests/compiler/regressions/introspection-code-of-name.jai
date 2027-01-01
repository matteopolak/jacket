// The header `compiler_get_nodes` returns for `code_of` a procedure has the procedure's name.
// Cites: [@jblow-stream-2026-01-27-compilersgiving, 2:15:01]
#import "Basic";
#import "Compiler";

plain :: (x: int) -> int {
    return x + 1;
}

#run {
    root := compiler_get_nodes(code_of(plain));

    assert(root.kind == .PROCEDURE_HEADER, "%", root.kind);

    name := (cast(*Code_Procedure_Header) root).name;

    assert(name == "plain", "the header is named \"%\"", name);
}

main :: () {}
