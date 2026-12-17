// Program_Print spells the scope directives and the `,scope(...)` flags as they are written.
#import "Basic";
#import "Compiler";
#import "String";
PP :: #import "Program_Print";

printed :: (code: Code) -> string {
    builder: String_Builder;

    assert(PP.print_expression(*builder, compiler_get_nodes(code)));
    return builder_to_string(*builder);
}

main :: () {
    text :: #run printed(#code {
        defer,scope(c) f();
        push_context,defer_pop(c) ctx;
        #scope_bind(s)(it, it_index);
        here :: #scope_ident(x);
        made :: #scope_make(#scope_parent(body));
        now :: #scope_current;
    });

    for line: string.[
        "defer,scope(c) {",
        "push_context,defer_pop(c) ctx",
        "#scope_bind(s)(it, it_index)",
        "#scope_ident(x)",
        "#scope_make(#scope_parent(body))",
        "#scope_current",
    ] {
        assert(contains(text, line), "missing: %", line);
    }
}
// Ours: how jaic's Program_Print spells scope directives
