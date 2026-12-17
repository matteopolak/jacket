// A walk that follows only a `#run`'s `procedure` reaches the code the `#run` evaluates.
#import "Basic";
Compiler :: #import "Compiler";
Code_Visit :: #import "Code_Visit";

add :: (a: int, b: int) -> int {
    return a + b;
}

kinds_below_run :: (code: Code) -> string {
    root := Compiler.compiler_get_nodes(code);
    nodes: [..] *Compiler.Code_Node;

    Code_Visit.get_recursive_nodes_depth_first(root, *nodes);

    builder: String_Builder;

    for nodes {
        if it.kind != .DIRECTIVE_RUN continue;
        run := cast(*Compiler.Code_Directive_Run) it;
        assert(run.procedure != null, "a #run has no procedure");
        append(*builder, tprint("%", run.procedure.kind));
    }

    return builder_to_string(*builder);
}

main :: () {
    expression := #run kinds_below_run(#code (#run add(1, 2)));
    block := #run kinds_below_run(#code (#run {
        return add(3, 4);
    }));

    print("% %\n", expression, block);
}

// Cites: [@jblow-stream-2022-07-11-bananas-resurrection, 0:19:45]
//= stdout
//| PROCEDURE_CALL BLOCK
