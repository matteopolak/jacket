// test: only(.LINUX,.MACOS)
// A distinct typedef with types in `from` is written with `#from(...)` after its type, and `from` needs `ISA` or `DISTINCT`.
#import "Basic";
B :: #import "Bindings_Generator";

main :: () {
    integer: B.CType;
    integer.size = 4;
    integer.number_flags = .SIGNED | ._32BIT;
    alias: B.Typedef;
    alias.kind = .TYPEDEF;
    alias.output_name = "Size";
    alias.type = *integer;
    alias.flags = .ISA;
    alias.from = .["s32", "u32"];
    builder: String_Builder;

    defer free_buffers(*builder);
    B.print_typedef(*builder, *alias);
    assert(!builder.failed);
    text := builder_to_string(*builder);

    defer free(text);
    assert(text == "Size :: #type,isa s32 #from(s32, u32);\n", "got %", text);
    plain: String_Builder;

    defer free_buffers(*plain);
    alias.flags = 0;
    B.print_typedef(*plain, *alias);
    assert(plain.failed, "`from` on a plain typedef is an error");
    print("ok\n");
}

// Ours: generator output for typedef from
//= exit 0
